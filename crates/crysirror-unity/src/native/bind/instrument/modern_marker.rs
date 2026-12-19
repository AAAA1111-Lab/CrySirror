// SPDX-License-Identifier: MPL-2.0
//! Register/lookup the original default ProfilerMarker(String) name in this
//! CLR's own marker catalog. No recorder, timing or native sampling claims.
use crate::native::{
    R, Shared,
    bind::{managed_utf16, matches_static_icall},
    host,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const OWNER: &str = "Unity.Profiling.LowLevel.Unsafe.ProfilerUnsafeUtility";
const FLAGS: &str = "Unity.Profiling.LowLevel.MarkerFlags";
const MAX_MARKER_NAME: usize = 1024;

fn marker_name(vm: &mut Runtime, arg: &Value, span: Option<&TypeHandle>) -> R<Option<String>> {
    if let Some(span) = span {
        return managed_utf16::read(vm, arg, span, MAX_MARKER_NAME);
    }
    if arg.is_null() {
        return Ok(None);
    }
    let units = vm.string_value(arg)?;
    if units.len() > MAX_MARKER_NAME {
        return Err(host("ProfilerMarker name exceeds string budget"));
    }
    Ok(Some(
        String::from_utf16(&units).map_err(|_| host("invalid UTF-16 marker name"))?,
    ))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let version = e.unity_version.as_str();
    let Some((a, mvid)) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
        .map(|(a, asm)| (a, asm.module_version_id))
    else {
        return;
    };
    let legacy_profile = match version {
        "2023.1.22f1" => Some([
            0x02, 0x39, 0x15, 0x1b, 0x95, 0x96, 0xc0, 0x4f, 0xa1, 0xda, 0x65, 0x94, 0x0b, 0x8a,
            0x08, 0xc2,
        ]),
        "2023.2.22f1" => Some([
            0x2c, 0xd7, 0xcd, 0xbc, 0xd4, 0x5d, 0x55, 0x4c, 0x9f, 0xdf, 0x1b, 0x1d, 0x0e, 0x9f,
            0xc0, 0xc5,
        ]),
        _ => None,
    };
    if !version.starts_with("6000.") && legacy_profile != Some(mvid) {
        return;
    }
    // The two original 2023 profiles differ: .1 passes a managed String
    // directly while .2 passes a typed borrowed UTF-16 ManagedSpanWrapper.
    let direct = version == "2023.1.22f1";
    let (create_name, get_name) = if direct {
        ("CreateMarker", "GetMarker")
    } else {
        ("CreateMarker_Injected", "GetMarker_Injected")
    };
    let Ok(create) = vm.find_method(a, OWNER, create_name, 4) else {
        return;
    };
    let Ok(get) = vm.find_method(a, OWNER, get_name, 1) else {
        return;
    };
    let Ok(flags) = vm.find_type(a, FLAGS) else {
        return;
    };
    let Ok(asm) = vm.assembly(a) else { return };
    let (Ok(c), Ok(g)) = (asm.method(create.token), asm.method(get.token)) else {
        return;
    };
    let sig = c.signature.params[0].clone();
    if !matches_static_icall(
        c,
        &[
            sig.clone(),
            TypeSig::U2,
            TypeSig::ValueType(flags.token),
            TypeSig::I4,
        ],
        &TypeSig::I,
    ) || !matches_static_icall(g, std::slice::from_ref(&sig), &TypeSig::I)
    {
        return;
    }
    let (param, span) = if direct {
        if sig != TypeSig::String {
            return;
        }
        ("System.String".to_owned(), None)
    } else {
        let Some((_, span)) = managed_utf16::parameter(vm, a, &sig) else {
            return;
        };
        (format!("{}&", managed_utf16::SPAN), Some(span))
    };
    let catalog = Arc::new(Mutex::new(HashMap::<String, isize>::new()));
    let writer = catalog.clone();
    let input = span.clone();
    vm.bind(
        MethodKey {
            type_name: OWNER.to_owned(),
            name: create_name.to_owned(),
            is_static: true,
            parameter_types: vec![
                param.clone(),
                "System.UInt16".into(),
                FLAGS.into(),
                "System.Int32".into(),
            ],
        },
        move |vm, a| {
            let [text, category, flags, metadata] = a else {
                return Err(host("wrong ProfilerMarker arity"));
            };
            if category.as_i32()? != 1 || flags.as_i32()? != 0 || metadata.as_i32()? != 0 {
                return Err(host(
                    "only default script ProfilerMarker metadata is supported",
                ));
            }
            let name = marker_name(vm, text, input.as_ref())?
                .filter(|s| !s.is_empty())
                .ok_or_else(|| host("ProfilerMarker requires a name"))?;
            let mut table = writer
                .lock()
                .map_err(|_| host("ProfilerMarker catalog lock"))?;
            if let Some(id) = table.get(&name) {
                return Ok(Some(Value::NativeInt(*id)));
            }
            if table.len() >= 8192 {
                return Err(host("ProfilerMarker catalog budget"));
            }
            let id = table.len() as isize + 1;
            table.insert(name, id);
            Ok(Some(Value::NativeInt(id)))
        },
    );
    vm.bind(
        MethodKey {
            type_name: OWNER.to_owned(),
            name: get_name.to_owned(),
            is_static: true,
            parameter_types: vec![param],
        },
        move |vm, a| {
            let [text] = a else {
                return Err(host("wrong GetMarker arity"));
            };
            let name = marker_name(vm, text, span.as_ref())?;
            let table = catalog
                .lock()
                .map_err(|_| host("ProfilerMarker catalog lock"))?;
            Ok(Some(Value::NativeInt(
                name.as_ref()
                    .and_then(|n| table.get(n))
                    .copied()
                    .unwrap_or(0),
            )))
        },
    );
}

#[test]
#[ignore = "requires exact original recent Linux Mono support DLLs"]
fn unity6_default_profiler_marker_original_registration_and_lookup() -> anyhow::Result<()> {
    use crate::native::session;
    use crysirror_dotnet::clr::value::ManagedByRef;
    let dir = std::path::PathBuf::from(std::env::var("UNITY_FRAMEWORK_DIR")?);
    let version = std::env::var("UNITY_FRAMEWORK_VERSION")?;
    let e = session::empty_engine(&version, [1280, 720]);
    let make = || -> anyhow::Result<_> {
        let mut vm = Runtime::with_game_config(Default::default());
        let scripting = dir.join("UnityEngine.ScriptingModule.dll");
        if scripting.exists() {
            vm.load_assembly(&std::fs::read(scripting)?)?;
        }
        let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        crate::native::bind::install(&mut vm, &e);
        Ok((vm, a))
    };
    let (mut vm, a) = make()?;
    let ty = vm.find_type(a, "Unity.Profiling.ProfilerMarker")?;
    let str_type = vm.builtin("System.String");
    let ctor = vm.find_method_by_signature(&ty, ".ctor", &[str_type])?;
    let get = vm.find_method(a, OWNER, "GetMarker", 1)?;
    assert!(vm.assembly(a)?.method(ctor.token)?.body.is_some());
    assert_eq!(
        vm.assembly(a)?.method(get.token)?.body.is_some(),
        version != "2023.1.22f1"
    );
    let test_name = "counters.試験😀";
    let name = Value::Object(vm.string(test_name)?);
    let _name = vm.root(name.as_object()?)?;
    assert_eq!(
        vm.invoke(get.clone(), &[name.clone()])?,
        Some(Value::NativeInt(0))
    );
    let marker = vm.default_value(&ty)?;
    let cell = vm.new_array(ty, vec![marker])?;
    let _root = vm.root(cell)?;
    let out = Value::ByRef(ManagedByRef::ArrayElement {
        array: cell,
        index: 0,
    });
    vm.invoke(ctor.clone(), &[out.clone(), name.clone()])?;
    let pointer = crate::native::bind::extras::get_field(&vm, &out, "m_Ptr")?;
    assert!(pointer.as_native_int()? > 0);
    assert_eq!(
        vm.invoke(get.clone(), &[name.clone()])?,
        Some(pointer.clone())
    );
    vm.invoke(ctor, &[out.clone(), name])?;
    assert_eq!(
        crate::native::bind::extras::get_field(&vm, &out, "m_Ptr")?,
        pointer
    );
    // Invalid input must not silently register a name in either ABI.
    let bad = vm.find_method(a, OWNER, "CreateMarker", 4)?;
    let long = Value::Object(vm.string(&"x".repeat(MAX_MARKER_NAME + 1))?);
    for rejected in [Value::Null, long] {
        assert!(
            vm.invoke(
                bad.clone(),
                &[rejected, Value::I32(1), Value::I32(0), Value::I32(0)],
            )
            .is_err()
        );
    }
    let (mut second, b) = make()?;
    let missing = second.find_method(b, OWNER, "GetMarker", 1)?;
    let unrelated = Value::Object(second.string(test_name)?);
    assert_eq!(
        second.invoke(missing, &[unrelated])?,
        Some(Value::NativeInt(0))
    );
    println!(
        "marker\\t{version}\\toriginal default ctor, stable name lookup and second CLR separation"
    );
    Ok(())
}
