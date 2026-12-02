// SPDX-License-Identifier: MPL-2.0
//! The first player scene, its MonoScript references and its managed message receivers.
use crate::{PPtr, Reader, SerializedFile, class_id as c};
use anyhow::{Context, Result, bail, ensure};
use crysirror_dotnet::clr::{
    MethodHandle, Runtime, TypeHandle, Value, heap::RootedObject, metadata::TypeSig,
    unity::serialized_field_handles,
};
use std::collections::{HashMap, HashSet};

pub struct SceneObject {
    pub id: i64,
    pub name: String,
    pub active_self: bool,
    pub active_in_hierarchy: bool,
    pub parent: Option<i64>,
    pub components: Vec<i64>,
}

pub struct SceneBehaviour {
    pub id: i64,
    pub game_object: i64,
    pub assembly: String,
    pub class_name: String,
    pub execution_order: i32,
    pub enabled: bool,
    pub fields: Vec<u8>,
}

pub struct StartupScene {
    pub game_objects: Vec<SceneObject>,
    pub behaviours: Vec<SceneBehaviour>,
}

fn local_id(ptr: PPtr) -> Result<i64> {
    ensure!(
        ptr.file_id == 0 && !ptr.is_null(),
        "expected a local scene object, found {ptr:?}"
    );
    Ok(ptr.path_id)
}

pub(crate) struct MonoScript {
    pub(crate) assembly: String,
    pub(crate) class_name: String,
    execution_order: i32,
}

impl MonoScript {
    pub(crate) fn read(file: &SerializedFile, script: PPtr) -> Result<Self> {
        let info = file
            .object(script.path_id)
            .with_context(|| format!("unresolved MonoScript {script:?}"))?;
        ensure!(
            info.class_id == c::MONO_SCRIPT,
            "{script:?} is class {}, expected MonoScript",
            info.class_id
        );
        let bytes = file.bytes(info)?;
        let mut r = Reader::new(&bytes);
        let _asset_name = r.string()?;
        let execution_order = r.i32()?;
        r.take(16)?; // serialized properties hash
        let class = r.string()?;
        let namespace = r.string()?;
        let class_name = if namespace.is_empty() {
            class
        } else {
            format!("{namespace}.{class}")
        };
        Ok(Self {
            assembly: r.string()?,
            class_name,
            execution_order,
        })
    }
}

impl StartupScene {
    pub fn read(
        level: &SerializedFile,
        mut open_external: impl FnMut(&str) -> Result<SerializedFile>,
    ) -> Result<Self> {
        ensure!(
            matches!(level.format, 17 | 21 | 22),
            "unsupported player scene format {}",
            level.format
        );
        let mut objects = Vec::new();
        let mut behaviours = Vec::new();
        let mut external = HashMap::new();
        let mut scripts = HashMap::new();
        let mut transforms = HashMap::new();
        let mut owners = HashMap::new();
        let mut field_bytes = 0usize;
        for info in &level.objects {
            if !matches!(
                info.class_id,
                c::GAME_OBJECT | c::TRANSFORM | c::RECT_TRANSFORM | c::MONO_BEHAVIOUR
            ) {
                continue;
            }
            let bytes = level.bytes(info)?;
            let mut r = Reader::new(&bytes);
            let id = info.path_id;
            match info.class_id {
                c::GAME_OBJECT => {
                    let count = r.count(12)?;
                    let mut components = Vec::with_capacity(count);
                    for _ in 0..count {
                        let component = local_id(r.pptr64()?)?;
                        ensure!(
                            owners.insert(component, id).is_none(),
                            "duplicate scene component {component}"
                        );
                        ensure!(
                            level.object(component).is_some(),
                            "missing component {component} on object {id}"
                        );
                        components.push(component);
                    }
                    let _layer = r.u32()?;
                    let name = r.string()?;
                    let _tag = r.u16()?;
                    let active_self = r.bool()?;
                    objects.push(SceneObject {
                        id,
                        name,
                        active_self,
                        active_in_hierarchy: false,
                        parent: None,
                        components,
                    });
                }
                c::TRANSFORM | c::RECT_TRANSFORM => {
                    let object = local_id(r.pptr64()?)?;
                    r.take(40)?; // local rotation, position and scale
                    let count = r.count(12)?;
                    r.take(count * 12)?;
                    let parent = r.pptr64()?;
                    let parent = if parent.is_null() {
                        None
                    } else {
                        Some(local_id(parent)?)
                    };
                    transforms.insert(id, (object, parent));
                }
                _ => {
                    let game_object = local_id(r.pptr64()?)?;
                    let enabled = r.bool()?;
                    r.align()?;
                    let script = r.pptr64()?;
                    let _name = r.string()?;
                    ensure!(
                        !script.is_null(),
                        "missing MonoScript on scene component {id}"
                    );
                    let script_asset = match scripts.entry(script) {
                        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                        std::collections::hash_map::Entry::Vacant(entry) => {
                            let file = if script.file_id == 0 {
                                level
                            } else {
                                let path = level.external(script.file_id)?;
                                if let std::collections::hash_map::Entry::Vacant(entry) =
                                    external.entry(script.file_id)
                                {
                                    entry.insert(
                                        open_external(path)
                                            .with_context(|| format!("MonoScript file {path}"))?,
                                    );
                                }
                                &external[&script.file_id]
                            };
                            entry.insert(
                                MonoScript::read(file, script)
                                    .with_context(|| format!("MonoBehaviour component {id}"))?,
                            )
                        }
                    };
                    field_bytes = field_bytes
                        .checked_add(script_asset.assembly.len())
                        .and_then(|n| n.checked_add(script_asset.class_name.len()))
                        .and_then(|n| n.checked_add(r.remaining()))
                        .context("scene script field size overflow")?;
                    ensure!(
                        field_bytes as u64 <= crate::MAX_OBJECT_BYTES,
                        "scene script data exceeds byte limit"
                    );
                    behaviours.push(SceneBehaviour {
                        id,
                        game_object,
                        assembly: script_asset.assembly.clone(),
                        class_name: script_asset.class_name.clone(),
                        execution_order: script_asset.execution_order,
                        enabled,
                        fields: bytes[r.position()..].to_vec(),
                    });
                }
            }
        }
        for b in &behaviours {
            ensure!(
                owners.get(&b.id) == Some(&b.game_object),
                "component {} GameObject ownership mismatch",
                b.id
            );
        }
        for (&transform, &(object, _)) in &transforms {
            ensure!(
                owners.get(&transform) == Some(&object),
                "transform {transform} GameObject ownership mismatch"
            );
        }
        for o in &mut objects {
            let mut found = o.components.iter().filter_map(|id| transforms.get(id));
            let (_, parent) = found
                .next()
                .with_context(|| format!("object {} has no Transform", o.id))?;
            ensure!(
                found.next().is_none(),
                "object {} has multiple transforms",
                o.id
            );
            o.parent = parent
                .map(|id| {
                    transforms
                        .get(&id)
                        .map(|t| t.0)
                        .context("missing parent transform")
                })
                .transpose()?;
        }
        let indices: HashMap<_, _> = objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
        let mut active = HashMap::new();
        for i in 0..objects.len() {
            let mut cur = Some(i);
            let mut path = Vec::new();
            let mut seen = HashSet::new();
            let mut state = true;
            while let Some(index) = cur {
                if let Some(&known) = active.get(&index) {
                    state = known;
                    break;
                }
                ensure!(seen.insert(index), "cyclic scene transform hierarchy");
                path.push(index);
                cur = objects[index]
                    .parent
                    .map(|p| {
                        indices
                            .get(&p)
                            .copied()
                            .context("missing parent GameObject")
                    })
                    .transpose()?;
            }
            for index in path.into_iter().rev() {
                state &= objects[index].active_self;
                objects[index].active_in_hierarchy = state;
                active.insert(index, state);
            }
        }
        behaviours.sort_by_key(|b| b.execution_order);
        Ok(Self {
            game_objects: objects,
            behaviours,
        })
    }
}

/// Resolve Unity messages on the most-derived declaring type, including private
/// messages inherited from game base classes. Static and parameterized overloads
/// are never Unity messages.
pub(crate) fn message(vm: &mut Runtime, ty: &TypeHandle, name: &str) -> Result<Option<MethodHandle>> {
    let mut current = ty.clone();
    let mut seen = HashSet::new();
    while !current.is_builtin() {
        ensure!(
            seen.len() < 128 && seen.insert(current.clone()),
            "invalid script inheritance"
        );
        let assembly = vm.assembly(current.assembly)?;
        let definition = assembly.type_def(current.token)?;
        for &token in &definition.methods {
            let method = assembly.method(token)?;
            if method.name == name
                && method.signature.has_this
                && method.signature.generic_arity == 0
                && method.signature.params.is_empty()
            {
                let mut handle = MethodHandle::new(current.assembly, token);
                handle.type_args = current.generic_args.clone();
                return Ok(Some(handle));
            }
        }
        if name == ".ctor" {
            break;
        }
        let Some(base) = definition.extends else {
            break;
        };
        current = vm.resolve_type(current.assembly, base, &current.generic_args, &[])?;
    }
    Ok(None)
}

struct Receiver {
    id: i64,
    class: String,
    instance: RootedObject,
    active: bool,
    enabled: bool,
    messages: [Option<MethodHandle>; 4],
}

pub struct SceneScripts {
    receivers: Vec<Receiver>,
    awake: bool,
    started: bool,
    failed: bool,
    coroutines: Vec<Coroutine>,
}

use crysirror_dotnet::clr::value::{FieldHandle, ManagedByRef, ObjectData, StructValue};

/// Player fields use little endian and align individual small scalar fields to
/// four bytes. Collections have different element packing and need their own
/// decoder; unsupported shapes fail at the specific field.
pub(crate) fn field_value(vm: &mut Runtime, field: &FieldHandle, r: &mut Reader<'_>) -> Result<Value> {
    let decl = vm.assembly(field.assembly)?.field(field.token)?;
    let sig = decl.ty.clone();
    Ok(match sig {
        TypeSig::Bool => {
            let v = r.u8()?;
            ensure!(v <= 1, "invalid serialized boolean");
            r.align()?;
            Value::I32(i32::from(v))
        }
        TypeSig::I1 => {
            let v = r.u8()? as i8;
            r.align()?;
            Value::I32(v.into())
        }
        TypeSig::U1 => {
            let v = r.u8()?;
            r.align()?;
            Value::I32(v.into())
        }
        TypeSig::I2 => {
            let v = r.i16()?;
            r.align()?;
            Value::I32(v.into())
        }
        TypeSig::U2 | TypeSig::Char => {
            let v = r.u16()?;
            r.align()?;
            Value::I32(v.into())
        }
        TypeSig::I4 | TypeSig::U4 => Value::I32(r.i32()?),
        TypeSig::I8 | TypeSig::U8 => Value::I64(r.i64()?),
        TypeSig::R4 => Value::F32(r.f32()?),
        TypeSig::R8 => Value::F64(f64::from_le_bytes(r.take(8)?.try_into()?)),
        TypeSig::String => Value::Object(vm.string(&r.string()?)?),
        TypeSig::ValueType(token) => {
            let ty = vm.resolve_type(field.assembly, token, &field.owner.generic_args, &[])?;
            // Unity serializes these math structures as the listed component
            // floats. Do not assume the layout of every native value type.
            let components: &[&str] = match vm.type_name(&ty)?.as_str() {
                "UnityEngine.Color" => &["r", "g", "b", "a"],
                "UnityEngine.Vector2" => &["x", "y"],
                "UnityEngine.Vector3" => &["x", "y", "z"],
                "UnityEngine.Vector4" | "UnityEngine.Quaternion" => &["x", "y", "z", "w"],
                other => bail!("unsupported serialized value type {other}"),
            };
            let assembly = vm.assembly(ty.assembly)?;
            let def = assembly.type_def(ty.token)?;
            let mut value = StructValue::new(ty.clone());
            for &component in components {
                let mut found = None;
                for &t in &def.fields {
                    let field = assembly.field(t)?;
                    if field.flags & 0x10 == 0 && field.name == component && field.ty == TypeSig::R4
                    {
                        found = Some(t);
                        break;
                    }
                }
                let token = found.with_context(|| format!("missing float field {component}"))?;
                value.fields.insert(
                    FieldHandle::new(ty.assembly, token, ty.clone()),
                    Value::F32(r.f32()?),
                );
            }
            Value::Struct(Box::new(value))
        }
        other => bail!("unsupported serialized field signature {other:?}"),
    })
}

struct Coroutine {
    owner: String,
    instance: RootedObject,
    move_next: MethodHandle,
    current: MethodHandle,
}
impl Coroutine {
    fn new(vm: &mut Runtime, obj: crysirror_dotnet::clr::ObjectRef, owner: String) -> Result<Self> {
        let instance = vm.root(obj)?;
        let ObjectData::Instance { ty, .. } = vm.heap.get(obj)? else {
            bail!("{owner} Start returned a non-iterator");
        };
        let ty = ty.clone();
        // C# iterator state machines may implement IEnumerator.Current explicitly.
        let move_next = match message(vm, &ty, "MoveNext")? {
            Some(m) => m,
            None => message(vm, &ty, "System.Collections.IEnumerator.MoveNext")?
                .context("missing IEnumerator.MoveNext")?,
        };
        let current = match message(vm, &ty, "System.Collections.IEnumerator.get_Current")? {
            Some(m) => m,
            None => message(vm, &ty, "get_Current")?.context("missing IEnumerator.Current")?,
        };
        Ok(Self {
            owner,
            instance,
            move_next,
            current,
        })
    }
    fn advance(&self, vm: &mut Runtime) -> Result<bool> {
        let args = [Value::Object(self.instance.object())];
        match vm
            .invoke(self.move_next.clone(), &args)
            .with_context(|| format!("{} Start.MoveNext", self.owner))?
        {
            Some(Value::I32(0)) => Ok(false),
            Some(Value::I32(_)) => {
                let yielded = vm.invoke(self.current.clone(), &args)?;
                ensure!(
                    yielded == Some(Value::Null),
                    "{} Start coroutine yielded an unsupported wait object",
                    self.owner
                );
                Ok(true)
            }
            _ => bail!("{} Start.MoveNext did not return a Boolean", self.owner),
        }
    }
}

impl SceneScripts {
    pub fn instantiate(vm: &mut Runtime, scene: &StartupScene) -> Result<Self> {
        let owners: HashMap<_, _> = scene.game_objects.iter().map(|o| (o.id, o)).collect();
        let mut receivers = Vec::new();
        for b in &scene.behaviours {
            let owner = owners
                .get(&b.game_object)
                .context("MonoBehaviour owner missing")?;
            let label = format!(
                "{} #{} {} on {} #{}",
                b.assembly, b.id, b.class_name, owner.name, owner.id
            );
            let result = (|| -> Result<_> {
                let name = b.assembly.strip_suffix(".dll").unwrap_or(&b.assembly);
                let mut candidates = vm
                    .assemblies()
                    .filter(|(_, a)| a.name.eq_ignore_ascii_case(name))
                    .map(|(id, _)| id);
                let assembly = candidates
                    .next()
                    .context("script assembly was not loaded")?;
                ensure!(
                    candidates.next().is_none(),
                    "ambiguous scene assembly {name}"
                );
                drop(candidates);
                let ty = vm.find_type(assembly, &b.class_name)?;
                let obj = vm.new_object(&ty)?;
                let instance = vm.root(obj)?;
                let ctor = message(vm, &ty, ".ctor")?
                    .context("missing parameterless script constructor")?;
                vm.invoke(ctor, &[Value::Object(obj)])
                    .context("script constructor")?;
                let mut r = Reader::new(&b.fields);
                for field in serialized_field_handles(vm, &ty)? {
                    let a = vm.assembly(field.assembly)?;
                    let field_name = a.field(field.token)?.name.clone();
                    ensure!(
                        !a.has_custom_attribute(field.token, "UnityEngine.SerializeReference")?,
                        "managed reference field {field_name} requires its reference registry"
                    );
                    let v = field_value(vm, &field, &mut r)
                        .with_context(|| format!("field {field_name}"))?;
                    vm.write_byref(&ManagedByRef::Field { object: obj, field }, v)?;
                }
                ensure!(
                    r.remaining() == 0,
                    "{} extra serialized script bytes",
                    r.remaining()
                );
                let mut messages = [None, None, None, None];
                for (slot, name) in messages
                    .iter_mut()
                    .zip(["Awake", "OnEnable", "Start", "Update"])
                {
                    *slot = message(vm, &ty, name)?;
                }
                Ok(Receiver {
                    id: b.id,
                    class: b.class_name.clone(),
                    instance,
                    messages,
                    active: owner.active_in_hierarchy,
                    enabled: b.enabled,
                })
            })();
            receivers.push(result.with_context(|| label)?);
        }
        Ok(Self {
            receivers,
            awake: false,
            started: false,
            failed: false,
            coroutines: Vec::new(),
        })
    }

    pub fn awake_and_enable(&mut self, vm: &mut Runtime) -> Result<()> {
        ensure!(!self.failed, "scene callback already failed");
        ensure!(!self.awake, "scene already awakened");
        self.failed = true;
        for rec in &self.receivers {
            if !rec.active {
                continue;
            }
            Self::invoke(vm, rec, 0, "Awake")?;
            if rec.enabled {
                Self::invoke(vm, rec, 1, "OnEnable")?;
            }
        }
        self.awake = true;
        self.failed = false;
        Ok(())
    }
    fn invoke(vm: &mut Runtime, rec: &Receiver, index: usize, name: &str) -> Result<Option<Value>> {
        let Some(method) = &rec.messages[index] else {
            return Ok(None);
        };
        vm.invoke(method.clone(), &[Value::Object(rec.instance.object())])
            .with_context(|| format!("scene component #{} {}::{name}", rec.id, rec.class))
    }

    pub fn start_and_update(&mut self, vm: &mut Runtime) -> Result<()> {
        ensure!(!self.failed, "scene callback already failed");
        ensure!(self.awake, "scene Start before Awake");
        self.failed = true;
        let mut pending = std::mem::take(&mut self.coroutines);
        if !self.started {
            self.started = true;
            for rec in self.receivers.iter().filter(|r| r.active && r.enabled) {
                match Self::invoke(vm, rec, 2, "Start")? {
                    Some(Value::Object(obj)) => {
                        let c = Coroutine::new(vm, obj, format!("{} #{}", rec.class, rec.id))?;
                        if c.advance(vm)? {
                            self.coroutines.push(c);
                        }
                    }
                    None | Some(Value::Null) => {}
                    other => bail!("{} Start returned unexpected value {other:?}", rec.class),
                }
            }
        }
        for rec in self.receivers.iter().filter(|r| r.active && r.enabled) {
            Self::invoke(vm, rec, 3, "Update")?;
        }
        for c in pending.drain(..) {
            if c.advance(vm)? {
                self.coroutines.push(c);
            }
        }
        self.failed = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::MemoryAssetReader;
    use crysirror_dotnet::clr::unity::TestHost;
    use std::sync::Arc;

    fn scene(active: bool, enabled: bool, fields: Vec<u8>) -> StartupScene {
        StartupScene {
            game_objects: vec![SceneObject {
                id: 1,
                name: "Runner".into(),
                active_self: active,
                active_in_hierarchy: active,
                parent: None,
                components: vec![2],
            }],
            behaviours: vec![SceneBehaviour {
                id: 2,
                game_object: 1,
                assembly: "UnityScript.dll".into(),
                class_name: "Fixtures.Mover".into(),
                execution_order: 0,
                enabled,
                fields,
            }],
        }
    }

    fn runtime() -> (Runtime, TestHost) {
        let mut vm = Runtime::new();
        vm.load_assembly(include_bytes!(
            "../../crysirror-dotnet/tests/fixtures/UnityEngine.TestShim.dll.bytes"
        ))
        .unwrap();
        vm.load_assembly(include_bytes!(
            "../../crysirror-dotnet/tests/fixtures/UnityScript.dll.bytes"
        ))
        .unwrap();
        let host = TestHost::install(&mut vm);
        (vm, host)
    }

    #[test]
    fn scene_messages_execute_game_il_on_the_restored_instance() {
        let (mut vm, host) = runtime();
        let mut scripts =
            SceneScripts::instantiate(&mut vm, &scene(true, true, 8f32.to_le_bytes().to_vec()))
                .unwrap();
        scripts.awake_and_enable(&mut vm).unwrap();
        scripts.start_and_update(&mut vm).unwrap();
        scripts.start_and_update(&mut vm).unwrap();
        let snapshot = host.snapshot().unwrap();
        assert_eq!(snapshot.events, [1, 2, 2]);
        assert_eq!(snapshot.positions[&1], [8.0, 0.5, 0.0]);
    }

    #[test]
    fn disabled_component_gets_awake_but_inactive_hierarchy_gets_no_messages() {
        for (active, enabled, expected) in [(true, false, vec![1]), (false, true, vec![])] {
            let (mut vm, host) = runtime();
            let mut scripts = SceneScripts::instantiate(
                &mut vm,
                &scene(active, enabled, 8f32.to_le_bytes().to_vec()),
            )
            .unwrap();
            scripts.awake_and_enable(&mut vm).unwrap();
            scripts.start_and_update(&mut vm).unwrap();
            assert_eq!(host.snapshot().unwrap().events, expected);
        }
    }

    #[test]
    fn incomplete_scene_data_reports_the_component_and_field_before_awake() {
        let (mut vm, host) = runtime();
        let error = SceneScripts::instantiate(&mut vm, &scene(true, true, vec![0; 2]))
            .err()
            .unwrap();
        let error = format!("{error:#}");
        assert!(
            error.contains("#2 Fixtures.Mover") && error.contains("Speed"),
            "{error}"
        );
        assert!(host.snapshot().unwrap().events.is_empty());
    }

    #[test]
    #[ignore = "set UNITY_SCENE_DATA to the installed game's Data directory"]
    fn installed_startup_scene_resolves_its_own_monoscripts() {
        let dir = std::path::PathBuf::from(std::env::var_os("UNITY_SCENE_DATA").unwrap());
        let open = |name: &str| -> Result<SerializedFile> {
            let path =
                crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, name)?;
            let bytes = std::fs::read(dir.join(path.relative()))?;
            SerializedFile::open(Arc::new(MemoryAssetReader(Arc::from(bytes))))
        };
        let level = open("level0").unwrap();
        let scene = StartupScene::read(&level, open).unwrap();
        assert!(!scene.game_objects.is_empty() && !scene.behaviours.is_empty());
        for b in &scene.behaviours {
            let owner = scene
                .game_objects
                .iter()
                .find(|o| o.id == b.game_object)
                .unwrap();
            assert!(owner.components.contains(&b.id));
            eprintln!(
                "{} #{} {} #{} {} {} bytes",
                owner.name,
                owner.id,
                b.assembly,
                b.id,
                b.class_name,
                b.fields.len()
            );
        }
    }
}
