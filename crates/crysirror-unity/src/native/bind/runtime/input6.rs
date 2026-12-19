// SPDX-License-Identifier: MPL-2.0
//! Unity 6 legacy Input C# wrappers use a managed UTF-16 span. Keep the
//! Burst byte*/length siblings unbound and share the ordinary frame state.
use super::key_code;
use crate::native::{
    Shared,
    bind::{managed_utf16, props::mono6::matches_call},
    host,
    math::boolean,
};
use crysirror_dotnet::clr::{Error, Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const MODULE: &str = "UnityEngine.InputLegacyModule";
const NAME: &str = "UnityEngine.Internal.InputUnsafeUtility";
const LIMIT: usize = 4096;

#[derive(Clone, Copy)]
enum Query {
    Key(Edge),
    Axis { raw: bool },
    Button(Edge),
}

#[derive(Clone, Copy)]
enum Edge {
    Held,
    Down,
    Up,
}

fn invalid_key(key: &str) -> Error {
    Error::Managed {
        type_name: "System.ArgumentException".into(),
        message: format!("Input Key named: {key} is unknown"),
        stack_trace: Vec::new(),
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !e.unity_version.starts_with("6000.") {
        return;
    }
    let Some(a) = vm
        .assemblies()
        .find(|(_, a)| a.name == MODULE)
        .map(|(a, _)| a)
    else {
        return;
    };
    for (method, query) in [
        ("GetKeyString_Injected", Query::Key(Edge::Held)),
        ("GetKeyDownString_Injected", Query::Key(Edge::Down)),
        ("GetKeyUpString_Injected", Query::Key(Edge::Up)),
        ("GetAxis_Injected", Query::Axis { raw: false }),
        ("GetAxisRaw_Injected", Query::Axis { raw: true }),
        ("GetButton_Injected", Query::Button(Edge::Held)),
        ("GetButtonDown_Injected", Query::Button(Edge::Down)),
        ("GetButtonUp_Injected", Query::Button(Edge::Up)),
    ] {
        let ret = match query {
            Query::Axis { .. } => TypeSig::R4,
            _ => TypeSig::Bool,
        };
        let Ok(m) = vm.find_method(a, NAME, method, 1) else {
            continue;
        };
        let Ok(def) = vm.assembly(a).and_then(|asm| asm.method(m.token)) else {
            continue;
        };
        let sig = def.signature.params[0].clone();
        if !matches_call(def, std::slice::from_ref(&sig), &ret) {
            continue;
        }
        let Some((_, span)) = managed_utf16::parameter(vm, a, &sig) else {
            continue;
        };
        let e = e.clone();
        vm.bind(
            MethodKey {
                type_name: NAME.into(),
                name: method.into(),
                is_static: true,
                parameter_types: vec![format!("{}&", managed_utf16::SPAN)],
            },
            move |vm, args| {
                let [arg] = args else {
                    return Err(host("wrong Unity input query arity"));
                };
                let text = managed_utf16::read(vm, arg, &span, LIMIT)?.unwrap_or_default();
                let input = e.input()?;
                match query {
                    Query::Key(edge) => {
                        // Unlike the legacy config parser, the original modern native key
                        // registry compares bytes without converting enum names or case.
                        let key = (!text.bytes().any(|b| b.is_ascii_uppercase()))
                            .then(|| key_code(&text))
                            .flatten()
                            .ok_or_else(|| invalid_key(&text))?;
                        let keys = match edge {
                            Edge::Held => &input.keys,
                            Edge::Down => &input.keys_down,
                            Edge::Up => &input.keys_up,
                        };
                        Ok(boolean(keys.contains(&key)))
                    }
                    Query::Axis { raw } => Ok(Some(Value::F32(
                        input.configured_axis_value(&text, raw).unwrap_or(0.0),
                    ))),
                    Query::Button(edge) => {
                        let edge = match edge {
                            Edge::Held => 0,
                            Edge::Down => 1,
                            Edge::Up => 2,
                        };
                        Ok(boolean(
                            input.configured_axis_button(&text, edge).unwrap_or(false),
                        ))
                    }
                }
            },
        );
    }
}

#[test]
#[ignore = "requires exact original Unity 6 Linux Mono assemblies"]
fn unity6_input_rejects_untyped_and_foreign_spans() -> anyhow::Result<()> {
    use crysirror_core::service::{InputFrame, buttons};
    use crysirror_dotnet::clr::value::ManagedByRef;
    use std::path::PathBuf;

    let fixture = PathBuf::from(std::env::var("UNITY_INPUT_FIXTURE")?);
    let version = fixture.file_name().unwrap().to_str().unwrap();
    let dir = fixture.join("Smoke_Data/Managed");
    let e = crate::native::session::empty_engine(version, [1280, 720]);
    let mut vm = Runtime::with_game_config(Default::default());
    for file in [
        "Unity.Scripting.dll",
        "UnityEngine.ScriptingModule.dll",
        "UnityEngine.CoreModule.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.InputLegacyModule.dll",
    ] {
        let p = dir.join(file);
        if p.is_file() {
            vm.load_assembly(&std::fs::read(p)?)?;
        }
    }
    super::super::install(&mut vm, &e);
    e.input()?.receive(
        InputFrame {
            buttons_down: buttons::ENTER,
            ..Default::default()
        },
        720.0,
    );
    let asm = vm.assemblies().find(|(_, a)| a.name == MODULE).unwrap().0;
    let m = vm.find_method(asm, NAME, "GetKeyString_Injected", 1)?;
    let sig = vm.assembly(asm)?.method(m.token)?.signature.params[0].clone();
    let (_, ty) = managed_utf16::parameter(&mut vm, asm, &sig).unwrap();
    fn slot(
        vm: &mut Runtime,
        ty: crysirror_dotnet::clr::TypeHandle,
    ) -> anyhow::Result<(Value, crysirror_dotnet::clr::heap::RootedObject)> {
        let initial = vm.default_value(&ty)?;
        let array = vm.new_array(ty, vec![initial])?;
        let root = vm.root(array)?;
        Ok((
            Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 }),
            root,
        ))
    }
    let (input, _root) = slot(&mut vm, ty)?;
    let owned = vm.allocate_domain_storage(12, 2)?;
    let mut foreign = Runtime::with_game_config(Default::default());
    let other = foreign.allocate_domain_storage(12, 2)?;
    let text = "return"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    vm.write_native(owned, &text)?;
    foreign.write_native(other, &text)?;
    for (begin, len, accept) in [
        (owned, 6, true),
        (other, 6, false),
        (owned, 7, false),
        (owned, -1, false),
        (1, 1, false),
        (1, 0, false), // ABI-valid empty name, native invalid key
    ] {
        crate::native::bind::extras::put_fields(
            &mut vm,
            &input,
            &[
                ("begin", Value::NativeInt(begin as isize)),
                ("length", Value::I32(len)),
            ],
        )?;
        let result = vm.invoke(m.clone(), &[input.clone()]);
        if accept {
            assert_eq!(result?, boolean(true));
        } else {
            assert!(
                result.is_err(),
                "invalid span or key silently accepted: {result:?}"
            );
        }
    }
    let wrong_type = vm.builtin("System.Int32");
    let (wrong, _root_wrong) = slot(&mut vm, wrong_type)?;
    assert!(vm.invoke(m.clone(), &[wrong]).is_err());
    assert!(vm.invoke(m, &[Value::NativeInt(owned as isize)]).is_err());
    Ok(())
}
