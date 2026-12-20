// SPDX-License-Identifier: MPL-2.0
//! Exact modern standalone Scene property and runtime scene creation contracts.
use super::handle::{self, HANDLE, SCENE, SceneHandleLayout};
use crate::native::{
    Engine, R, Shared,
    bind::{
        binding_spans::Allocator,
        extras::get_field,
        managed_utf16,
        props::mono6::{matches_call, verified_linux_core},
    },
    host,
};
use crysirror_dotnet::clr::{
    Error, Runtime, TypeHandle, Value,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};
use std::sync::Arc;

const MANAGER: &str = "UnityEngine.SceneManagement.SceneManager";
const PARAMETERS: &str = "UnityEngine.SceneManagement.CreateSceneParameters";
const PHYSICS: &str = "UnityEngine.SceneManagement.LocalPhysicsMode";
const PATH: &str = "GetPathInternal_Injected";
const NAME: &str = "GetNameInternal_Injected";
const SET: &str = "SetNameInternal_Injected";
const CREATE: &str = "CreateScene_Injected";

#[derive(Clone)]
enum HandleAbi {
    Id32,
    Typed(Arc<SceneHandleLayout>),
}
impl HandleAbi {
    fn method_type(&self) -> String {
        match self {
            Self::Id32 => "System.Int32".into(),
            Self::Typed(_) => format!("{HANDLE}&"),
        }
    }
    fn value_type(&self) -> TypeSig {
        match self {
            Self::Id32 => TypeSig::I4,
            Self::Typed(abi) => TypeSig::ValueType(abi.ty.token),
        }
    }
    fn parameter(&self) -> TypeSig {
        match self {
            Self::Id32 => TypeSig::I4,
            Self::Typed(_) => TypeSig::ByRef(Box::new(self.value_type())),
        }
    }
    fn read(&self, vm: &Runtime, arg: &Value) -> R<i32> {
        match (self, arg) {
            (Self::Id32, Value::I32(v)) => Ok(*v),
            (Self::Typed(abi), v) => abi.read_ref(vm, v),
            _ => Err(host("expected exact standalone Scene handle")),
        }
    }
}
struct Shape {
    scene: TypeHandle,
    handle: HandleAbi,
    span: TypeHandle,
    parameters: TypeHandle,
}

fn is_call(source: &MethodDef, target: &MethodDef) -> bool {
    source.body.as_ref().is_some_and(|b| {
        b.code
            .windows(5)
            .any(|w| w[0] == 0x28 && w[1..] == target.token.to_le_bytes())
    })
}

fn detect(vm: &mut Runtime, e: &Engine) -> Option<Shape> {
    // The typed routes belong to our verified standalone asset topology;
    // the bare registry scanner and other players keep prior fallback.
    let file = e.bundles().ok()?.resource_file?;
    if !e.files().ok()?.files.get(file).is_some_and(|f| {
        f.file.platform == 24 && f.file.format == 22 && f.file.unity_version == e.unity_version
    }) {
        return None;
    }
    let (leaves, wrappers, public) = match e.unity_version.as_str() {
        "2023.2.22f1" => (
            [0x2833, 0x2835, 0x2836, 0x2885],
            [0x280f, 0x2811, 0x2812, 0x2853],
            [0x2822, 0x2823, 0x2824, 0x2864],
        ),
        "6000.0.85f2" => (
            [0x2912, 0x2914, 0x2915, 0x2964],
            [0x28ee, 0x28f0, 0x28f1, 0x2932],
            [0x2901, 0x2902, 0x2903, 0x2943],
        ),
        "6000.7.0f1" => (
            [0x2ef1, 0x2ef3, 0x2ef4, 0x2f80],
            [0x2ec4, 0x2ec6, 0x2ec7, 0x2f49],
            [0x2edc, 0x2edd, 0x2ede, 0x2f5d],
        ),
        _ => return None,
    };
    let (a, asm) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    })?;
    let scene = vm.find_type(a, SCENE).ok()?;
    let manager = vm.find_type(a, MANAGER).ok()?;
    let parameters = vm.find_type(a, PARAMETERS).ok()?;
    let physics = vm.find_type(a, PHYSICS).ok()?;
    let fields = &asm.type_def(parameters.token).ok()?.fields;
    let [f] = fields.as_slice() else { return None };
    let f = asm.field(*f).ok()?;
    if f.name != "m_LocalPhysicsMode"
        || f.flags & 0x10 != 0
        || f.ty != TypeSig::ValueType(physics.token)
    {
        return None;
    }
    let (_, layout) = SceneHandleLayout::from_scene(vm, &scene).ok()?;
    let handle = match (layout, e.unity_version.as_str()) {
        (Some(abi), "6000.7.0f1") => HandleAbi::Typed(Arc::new(abi)),
        (None, "2023.2.22f1" | "6000.0.85f2") => HandleAbi::Id32,
        _ => return None,
    };
    let def = |t: u32| asm.method(0x0600_0000 | t).ok();
    let span_sig = def(leaves[0])?.signature.params.get(1)?.clone();
    for (i, (entry, cover, export)) in [
        (PATH, "GetPathInternal", "get_path"),
        (NAME, "GetNameInternal", "get_name"),
        (SET, "SetNameInternal", "set_name"),
        (CREATE, "CreateScene", "CreateScene"),
    ]
    .into_iter()
    .enumerate()
    {
        let m = def(leaves[i])?;
        let w = def(wrappers[i])?;
        let p = def(public[i])?;
        let owner = if i == 3 { manager.token } else { scene.token };
        let args = if i != 3 {
            vec![handle.parameter(), span_sig.clone()]
        } else {
            vec![
                span_sig.clone(),
                TypeSig::ByRef(Box::new(TypeSig::ValueType(parameters.token))),
                TypeSig::ByRef(Box::new(TypeSig::ValueType(scene.token))),
            ]
        };
        if m.owner != owner
            || w.owner != owner
            || p.owner != owner
            || m.name != entry
            || w.name != cover
            || p.name != export
            || m.flags & 7 != 1
            || p.flags & 7 != 6
            || !matches_call(m, &args, &TypeSig::Void)
            || !is_call(w, m)
            || !is_call(p, w)
        {
            return None;
        }
    }
    let (_, span) = managed_utf16::parameter(vm, a, &span_sig)?;
    let span_asm = vm.assembly(span.assembly).ok()?;
    if match e.unity_version.as_str() {
        "6000.7.0f1" => {
            span_asm.name != "UnityEngine.ScriptingModule"
                || u128::from_le_bytes(span_asm.module_version_id)
                    != 0x1bb006f45e425f8a4c5c41c79045a295
        }
        _ => span.assembly != a,
    } {
        return None;
    }
    Some(Shape {
        scene,
        handle,
        span,
        parameters,
    })
}

fn managed(kind: &str, message: String) -> Error {
    Error::Managed {
        type_name: format!("System.{kind}"),
        message,
        stack_trace: Vec::new(),
    }
}

pub(in crate::native::bind) fn install(
    vm: &mut Runtime,
    e: &Shared,
    allocator: &Allocator,
) -> bool {
    let Some(s) = detect(vm, e) else { return false };
    let handle_ty = s.handle.method_type();
    let span_ref = format!("{}&", managed_utf16::SPAN);
    for (name, path) in [(PATH, true), (NAME, false)] {
        let view = e.clone();
        let handle = s.handle.clone();
        let span = s.span.clone();
        let allocator = allocator.clone();
        vm.bind(
            MethodKey::new(SCENE, name, &[&handle_ty, &span_ref], true),
            move |vm, args| {
                let [key, out] = args else {
                    return Err(host("expected Scene getter ABI"));
                };
                let id = handle.read(vm, key)?;
                managed_utf16::typed_referenced_value(vm, out, &span)?;
                let value = view.world()?.scene(id).map(|sc| {
                    let field = if path { &sc.path } else { &sc.name };
                    field.split('\0').next().unwrap_or_default().to_owned()
                });
                allocator.write_optional_string(vm, out, value.as_deref())?;
                Ok(None)
            },
        );
    }
    let view = e.clone();
    let handle = s.handle;
    let span = s.span.clone();
    vm.bind(
        MethodKey::new(SCENE, SET, &[&handle_ty, &span_ref], true),
        move |vm, args| {
            let [key, arg] = args else { return Err(host("expected Scene setter ABI")); };
            let id = handle.read(vm, key)?;
            let value = managed_utf16::read(vm, arg, &span, 32_768)?.unwrap_or_default();
            let mut w = view.world()?;
            let Some(scene) = w.scene_mut(id) else { return Ok(None) };
            if !scene.path.is_empty() {
                return Err(managed("InvalidOperationException", format!(
                    "Setting a name on a saved scene is not allowed (the filename is used as name). Scene: '{}'",
                    scene.path
                )));
            }
            scene.name = value;
            Ok(None)
        },
    );

    // This exact shape wins over the old name/arity hook. It uses caller's
    // typed ByRefs, not String and not a host memory address. The prior
    // registration was counted already, so this is a behavior correction.
    let view = e.clone();
    let parameters_ref = format!("{PARAMETERS}&");
    let scene_ref = format!("{SCENE}&");
    vm.bind(
        MethodKey::new(
            MANAGER,
            CREATE,
            &[&span_ref, &parameters_ref, &scene_ref],
            true,
        ),
        move |vm, args| {
            let [arg, parameters, Value::ByRef(out)] = args else {
                return Err(host("expected exact SceneManager.CreateScene ABI"));
            };
            let params = managed_utf16::typed_referenced_value(vm, parameters, &s.parameters)?;
            if get_field(vm, &params, "m_LocalPhysicsMode")?.as_i32()? != 0 {
                return Err(host(
                    "modern CreateScene with a local physics world is not verified",
                ));
            }
            let result = vm.read_byref(out)?;
            if !matches!(&result, Value::Struct(v) if v.ty == s.scene) {
                return Err(host(
                    "CreateScene must return a Scene to a typed same-domain reference",
                ));
            }
            let Some(name) = managed_utf16::read(vm, arg, &s.span, 32_768)? else {
                return Err(managed(
                    "ArgumentNullException",
                    "Value cannot be null.".to_owned(),
                ));
            };
            if name.is_empty() {
                return Err(managed(
                    "ArgumentException",
                    "The input scene name cannot be empty".to_owned(),
                ));
            }
            if name.contains(['/', '\\', '\0']) {
                return Err(host("modern CreateScene path-like names are not verified"));
            }
            let mut w = view.world()?;
            if w.scenes.iter().any(|x| x.name == name) {
                return Err(managed(
                    "ArgumentException",
                    format!("Scene with name \"{name}\" already exists"),
                ));
            }
            let id = w.new_scene(&name, "", -1);
            let publish = handle::scene_value(vm, s.scene.clone(), id)
                .and_then(|v| vm.write_byref(out, v).map_err(Into::into));
            if let Err(err) = publish {
                w.scenes.retain(|x| x.handle != id);
                return Err(err);
            }
            w.scene_mut(id)
                .expect("the new Scene is owned in this world")
                .loaded = true;
            Ok(None)
        },
    );
    true
}

#[cfg(test)]
#[path = "modern_mono_metadata_tests.rs"]
mod tests;
