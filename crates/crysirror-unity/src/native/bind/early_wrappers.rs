// SPDX-License-Identifier: MPL-2.0
//! The 1.6 standalone DLL routes a subset of public static methods to
//! private same-ABI InternalCalls. Use only verified, stateless relays to
//! the actual player clock, input, screen, and application settings.
use super::Runtime;
use crysirror_dotnet::clr::metadata::TypeSig;

const TIME: &str = "UnityEngine.Time";
const SCREEN: &str = "UnityEngine.Screen";
const APP: &str = "UnityEngine.Application";
const INPUT: &str = "UnityEngine.Input";

fn direct_call(code: &[u8], arity: usize) -> Option<u32> {
    // ldarg.0 (one argument only); call MethodDef; ret.
    let bytes = match arity {
        0 => code,
        1 => code.strip_prefix(&[0x02])?,
        _ => return None,
    };
    let &[0x28, lo, mid, hi, 0x06, 0x2a] = bytes else {
        return None;
    };
    Some(u32::from_le_bytes([lo, mid, hi, 0x06]))
}

pub(super) fn target(vm: &Runtime, owner: &str, name: &str, arity: usize) -> Option<String> {
    use TypeSig::{Bool, I4, R4, String, Void};
    let (arg, result) = match (owner, name) {
        (
            TIME,
            "get_time"
            | "get_timeSinceLevelLoad"
            | "get_deltaTime"
            | "get_fixedTime"
            | "get_fixedDeltaTime"
            | "get_timeScale"
            | "get_realtimeSinceStartup",
        ) => (None, R4),
        (TIME, "get_frameCount" | "get_captureFramerate")
        | (SCREEN, "get_width" | "get_height") => (None, I4),
        (TIME, "set_fixedDeltaTime" | "set_timeScale") => (Some(R4), Void),
        (TIME, "set_captureFramerate") => (Some(I4), Void),
        (APP, "get_runInBackground")
        | (SCREEN, "get_fullScreen")
        | (INPUT, "get_anyKey" | "get_anyKeyDown") => (None, Bool),
        (APP, "set_runInBackground") | (SCREEN, "set_fullScreen") => (Some(Bool), Void),
        (APP, "Quit" | "CancelQuit") => (None, Void),
        (INPUT, "GetKey" | "GetKeyDown" | "GetKeyUp") => (Some(String), Bool),
        (INPUT, "GetMouseButton" | "GetMouseButtonDown" | "GetMouseButtonUp") => (Some(I4), Bool),
        _ => return None,
    };
    if arity != arg.as_slice().len() {
        return None;
    }
    let (module, asm) = vm.assemblies().find(|(_, a)| a.name == "UnityEngine")?;
    let public = asm
        .method(vm.find_method(module, owner, name, arity).ok()?.token)
        .ok()?;
    let sig = &public.signature;
    let body = public.body.as_ref()?;
    if sig.has_this
        || sig.generic_arity != 0
        || sig.params != arg.as_slice()
        || sig.return_type != result
        || !body.exception_clauses.is_empty()
    {
        return None;
    }
    let callee = asm.method(direct_call(&body.code, arity)?).ok()?;
    if callee.owner != public.owner
        || !callee.name.starts_with("Internal_")
        || callee.signature != *sig
        || callee.flags & 0x0410 != 0x10
        || callee.impl_flags & 0x1000 == 0
        || callee.impl_flags & 3 == 3
        || callee.body.is_some()
        || vm
            .find_method(module, owner, &callee.name, arity)
            .ok()?
            .token
            != callee.token
    {
        return None;
    }
    Some(callee.name.clone())
}

#[test]
fn only_simple_methoddef_relays_are_accepted() {
    assert_eq!(direct_call(&[2, 40, 3, 2, 1, 6, 42], 1), Some(0x06010203));
    assert_eq!(direct_call(&[40, 3, 2, 1, 6, 42], 0), Some(0x06010203));
    for bytes in [
        &[2, 40, 3, 2, 1, 6, 42][..],
        &[40, 3, 2, 1, 10, 42],
        &[40, 3, 2, 1, 6, 0, 42],
    ] {
        assert_eq!(direct_call(bytes, 0), None);
    }
    assert_eq!(direct_call(&[40, 3, 2, 1, 6, 42], 1), None);
}

#[test]
#[ignore = "set UNITY_FRAMEWORK_DIR to the original Unity 1.6.2 desktop framework"]
fn original_early_wrappers() -> anyhow::Result<()> {
    use super::Value;
    use crate::native::session;
    use crysirror_core::service::{InputFrame, buttons};
    use std::{env, fs, path::PathBuf};
    let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let id = vm.load_assembly(&fs::read(dir.join("UnityEngine.dll"))?)?;
    let e = session::empty_engine("1.6.2", [817, 491]);
    super::install(&mut vm, &e);
    let check = |vm: &mut Runtime,
                 owner: &str,
                 name: &str,
                 args: &[Value],
                 expected: Option<Value>|
     -> anyhow::Result<()> {
        let private = target(vm, owner, name, args.len()).expect("missing direct relay");
        assert!(
            vm.has_named_binding(owner, &private, args.len(), true),
            "{private}"
        );
        assert!(
            !vm.has_named_binding(owner, name, args.len(), true),
            "IL shadowed for {name}"
        );
        assert_eq!(vm.invoke_static(id, owner, name, args)?, expected, "{name}");
        Ok(())
    };
    {
        let mut c = e.clock.lock().unwrap();
        c.time = 17.25;
        c.fixed_time = 7.75;
        c.level_load_time = 2.0;
        c.realtime = 19.5;
        c.delta = 0.125;
        c.frame = 91;
    }
    for (name, value) in [
        ("get_time", 17.25),
        ("get_timeSinceLevelLoad", 15.25),
        ("get_fixedTime", 7.75),
        ("get_realtimeSinceStartup", 19.5),
        ("get_deltaTime", 0.125),
    ] {
        check(&mut vm, TIME, name, &[], Some(Value::F32(value)))?;
    }
    check(&mut vm, TIME, "get_frameCount", &[], Some(Value::I32(91)))?;
    for (owner, property, value) in [
        (TIME, "timeScale", Value::F32(0.75)),
        (TIME, "fixedDeltaTime", Value::F32(0.03125)),
        (TIME, "captureFramerate", Value::I32(25)),
        (SCREEN, "fullScreen", Value::I32(1)),
        (APP, "runInBackground", Value::I32(1)),
    ] {
        check(
            &mut vm,
            owner,
            &format!("set_{property}"),
            std::slice::from_ref(&value),
            None,
        )?;
        check(&mut vm, owner, &format!("get_{property}"), &[], Some(value))?;
    }
    e.clock.lock().unwrap().in_fixed = true;
    check(
        &mut vm,
        TIME,
        "get_deltaTime",
        &[],
        Some(Value::F32(0.03125)),
    )?;
    check(&mut vm, TIME, "get_time", &[], Some(Value::F32(7.75)))?;
    assert_eq!(e.clock()?.capture_delta, 0.04);
    check(&mut vm, SCREEN, "get_width", &[], Some(Value::I32(817)))?;
    check(&mut vm, SCREEN, "get_height", &[], Some(Value::I32(491)))?;
    check(&mut vm, APP, "Quit", &[], None)?;
    assert!(e.settings()?.quit_requested);
    check(&mut vm, APP, "CancelQuit", &[], None)?;
    assert!(!e.settings()?.quit_requested);
    let mask = buttons::MOUSE_LEFT | buttons::ESCAPE;
    for (down, pressed, released) in [
        (true, true, false),
        (true, false, false),
        (false, false, true),
    ] {
        e.input()?.receive(
            InputFrame {
                buttons_down: if down { mask } else { 0 },
                buttons_pressed: if pressed { mask } else { 0 },
                ..Default::default()
            },
            491.0,
        );
        for (suffix, value) in [("", down), ("Down", pressed), ("Up", released)] {
            let expected = Some(Value::I32(i32::from(value)));
            let arg = Value::Object(vm.string("escape")?);
            check(
                &mut vm,
                INPUT,
                &format!("GetKey{suffix}"),
                &[arg],
                expected.clone(),
            )?;
            check(
                &mut vm,
                INPUT,
                &format!("GetMouseButton{suffix}"),
                &[Value::I32(0)],
                expected.clone(),
            )?;
            if suffix != "Up" {
                check(
                    &mut vm,
                    INPUT,
                    &format!("get_anyKey{suffix}"),
                    &[],
                    expected,
                )?;
            }
        }
    }
    Ok(())
}
