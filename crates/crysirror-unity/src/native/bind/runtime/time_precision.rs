// SPDX-License-Identifier: MPL-2.0
//! Double-precision reads of the player clock. These are differences in the
//! managed Unity ABI, not new clocks, altered time steps or rounding to f32.
use super::{R, Runtime, Shared, Value};
use crate::native::{Clock, bind::matches_static_icall as matches_call};
use crysirror_dotnet::clr::{metadata::TypeSig, runtime::MethodKey};

const TIME: &str = "UnityEngine.Time";
const QUERIES: [(&str, fn(&Clock) -> f64); 3] = [
    ("get_fixedTimeAsDouble", |clock| clock.fixed_time),
    ("get_fixedUnscaledTimeAsDouble", |clock| {
        clock.fixed_unscaled_time
    }),
    ("get_unscaledTimeAsDouble", Clock::current_unscaled_time),
];

fn owner(vm: &Runtime) -> Option<usize> {
    let mut modules = vm
        .assemblies()
        .filter(|(_, a)| a.name == "UnityEngine.CoreModule" && a.type_def_by_name(TIME).is_some());
    let (module, _) = modules.next()?;
    modules.next().is_none().then_some(module)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(module) = owner(vm) else {
        return;
    };
    for (name, read) in QUERIES {
        let Ok(original) = vm.find_method(module, TIME, name, 0) else {
            continue;
        };
        let Ok(decl) = vm.assembly(module).and_then(|a| a.method(original.token)) else {
            continue;
        };
        if !matches_call(decl, &[], &TypeSig::R8) || vm.has_any_binding(TIME, name, 0, true) {
            continue;
        }
        let e = e.clone();
        vm.bind(
            MethodKey::new(TIME, name, &[], true),
            move |_, _| -> R<Option<Value>> {
                let clock = e.clock()?;
                Ok(Some(Value::F64(read(&clock))))
            },
        );
    }
}

#[test]
#[ignore = "set UNITY_FRAMEWORK_DIR to original UnityEngine*.dll and UNITY_FRAMEWORK_VERSION"]
fn original_mono_time_double_uses_fixed_step_and_unscaled_clock() -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use crysirror_dotnet::clr::MethodHandle;
    use std::{env, fs, path::PathBuf};

    let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let expected = env::var("UNITY_TIME_EXPECT")
        .unwrap_or_else(|_| "3".to_owned())
        .parse::<usize>()?;
    let mut vm = Runtime::with_game_config(Default::default());
    let m = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = crate::native::session::empty_engine(&version, [320, 200]);
    crate::native::bind::install(&mut vm, &e);

    let mut handle = Vec::new();
    for (name, _) in QUERIES {
        if let Ok(method) = vm.find_method(m, TIME, name, 0) {
            let decl = vm.assembly(m)?.method(method.token)?;
            ensure!(
                matches_call(decl, &[], &TypeSig::R8),
                "original {name} altered ABI"
            );
            assert!(vm.has_any_binding(TIME, name, 0, true));
            handle.push(method);
        } else {
            assert!(!vm.has_any_binding(TIME, name, 0, true));
        }
    }
    assert_eq!(handle.len(), expected);
    if expected == 0 {
        eprintln!("time-double\t{version}\t0 original declarations; installed none");
        return Ok(());
    }
    assert_eq!(expected, 3);
    let read = |vm: &mut Runtime, method: &MethodHandle| -> anyhow::Result<f64> {
        match vm
            .invoke(method.clone(), &[])?
            .context("original double result")?
        {
            Value::F64(value) => Ok(value),
            other => anyhow::bail!("original Time getter returned {}", other.kind()),
        }
    };
    let all = |vm: &mut Runtime| -> anyhow::Result<[f64; 3]> {
        Ok([
            read(vm, &handle[0])?,
            read(vm, &handle[1])?,
            read(vm, &handle[2])?,
        ])
    };
    // Binary-exact fractions past the threshold where float rounding would
    // lose these values. Use the same frame and fixed scheduler as Session.
    let time = f64::from(1u32 << 25) + 0.125;
    let unscaled = f64::from(1u32 << 26) + 0.375;
    {
        let mut c = e.clock.lock().unwrap();
        *c = Clock {
            time_scale: 0.5,
            maximum_delta: 0.5,
            fixed_delta: 0.125,
            time,
            unscaled_time: unscaled,
            fixed_time: time,
            fixed_unscaled_time: unscaled,
            ..Clock::default()
        };
        c.advance_frame(500, 500);
    }
    assert_eq!(all(&mut vm)?, [time, unscaled, unscaled + 0.5]);
    let mut observed = Vec::new();
    crate::native::clock::fixed_updates(&e, || {
        let x = all(&mut vm).map_err(crate::native::anyhow_err)?;
        observed.push(x);
        Ok(())
    })?;
    assert_eq!(
        observed,
        [
            [time + 0.125, unscaled + 0.25, unscaled + 0.25],
            [time + 0.25, unscaled + 0.5, unscaled + 0.5],
        ]
    );
    let set_speed = vm.find_method(m, TIME, "set_timeScale", 1)?;
    vm.invoke(set_speed, &[Value::F32(0.0)])?;
    {
        let mut c = e.clock.lock().unwrap();
        c.advance_frame(250, 750);
    }
    crate::native::clock::fixed_updates(&e, || {
        Err(crate::native::host(
            "fixed scheduler ran while original timeScale was zero",
        ))
    })?;
    assert_eq!(
        all(&mut vm)?,
        [time + 0.25, unscaled + 0.5, unscaled + 0.75]
    );
    eprintln!(
        "time-double\t{version}\t3 original Double MethodDefs, fixed scheduler and paused frame distinguish f64"
    );
    Ok(())
}
