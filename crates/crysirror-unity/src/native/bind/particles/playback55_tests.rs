// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::Context;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "exact Unity 5.5.6f1 Win64 standalone playback oracle; UNITY_555_PARTICLE_PLAYBACK_ORACLE"]
fn unity_555_particle_playback_legacy_matches_stock() -> anyhow::Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_555_PARTICLE_PLAYBACK_ORACLE").context("stock Win64 fixture")?,
    );
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("stock-markers.txt"))?;
    let mut expected = stock.lines();
    let mut vm = Runtime::with_game_config(Default::default());
    let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    assert!(!verified(&vm, &e));
    vm.load_assembly(&fs::read(managed.join("mscorlib.dll"))?)?;
    vm.load_assembly(&fs::read(managed.join("UnityEngine.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(managed.join("Assembly-CSharp.dll"))?)?;
    for (version, target) in [("5.5.6f1", Some(5)), ("5.5.7f1", Some(19))] {
        let wrong = crate::native::session::empty_engine_for_target(version, [80, 45], target);
        assert!(!verified(&vm, &wrong));
    }
    assert!(verified(&vm, &e));
    let scene = e
        .world()?
        .new_scene("Particle playback", "ParticlePlayback.unity", 0);
    e.world()?.active_scene = scene;
    crate::native::bind::install(&mut vm, &e);
    assert!(!vm.has_any_binding(PS, "Internal_Simulate", 4, true));
    for &(_, name, action) in CALLS {
        let arity = if matches!(action, Operation::Stop) {
            2
        } else {
            1
        };
        assert!(vm.has_any_binding(PS, name, arity, true), "{name}");
    }
    let call = |vm: &mut Runtime, method: &str, args: &[Value]| {
        vm.invoke_static(probe, "LifecycleSmoke", method, args)
            .with_context(|| format!("original CIL helper {method} ({args:?})"))
    };
    call(&mut vm, "Setup", &[])?;
    let phases = call(&mut vm, "PhaseCount", &[])?
        .context("phase count")?
        .as_i32()?;
    let owners = call(&mut vm, "OwnerCount", &[])?
        .context("system count")?
        .as_i32()?;
    assert_eq!((phases, owners), (31, 4));
    let mut identical = 0;
    let mut count = 0;
    let mut max_delta = 0.0f32;
    for phase in 0..phases {
        call(&mut vm, "Phase", &[Value::I32(phase)])?;
        for owner in 0..owners {
            let input = [Value::I32(owner)];
            let flags = call(&mut vm, "State", &input)?
                .context("status")?
                .as_i32()?;
            let living = call(&mut vm, "Count", &input)?.context("count")?.as_i32()?;
            let time = f32_arg(&call(&mut vm, "TimeAt", &input)?.context("time")?)?;
            let key = format!("CRYSPARTICLE55:{phase}:{owner}:{flags}:{living}:");
            let expected = expected
                .next()
                .context("stock state row")?
                .strip_prefix(&key)
                .with_context(|| format!("stock state/count differs for {key}"))?;
            let bits = u32::from_str_radix(expected, 16)?;
            let delta = (f32::from_bits(bits) - time).abs();
            assert!(delta <= 1e-6, "{key} expected 0x{bits:08x} time {time}");
            max_delta = max_delta.max(delta);
            identical += usize::from(bits == time.to_bits());
            count += 1;
            println!("{key}{:08X}", time.to_bits());
        }
    }
    assert!(expected.next().is_none());
    println!("time lanes: {identical}/{count} bit identical; max abs delta {max_delta}");
    let io = fs::read_to_string(fixture.join("stock-io.txt"))?;
    let mut rows = io.lines();
    for space in 0..2 {
        let key = format!("CRYSPARTICLEIO55:{space}:");
        let oracle = rows
            .next()
            .context("original script buffer")?
            .strip_prefix(&key)
            .context("stock I/O space")?
            .split(':')
            .map(|part| u32::from_str_radix(part, 16))
            .collect::<Result<Vec<_>, _>>()?;
        let actual =
            call(&mut vm, "IoReadback", &[Value::I32(space)])?.context("script I/O array")?;
        let actual = vm.array_values(&actual)?;
        assert_eq!(oracle.len(), 12);
        assert_eq!(actual.len(), oracle.len());
        let mut hex = Vec::new();
        for (index, (actual, stock)) in actual.iter().zip(oracle).enumerate() {
            let actual = f32_arg(actual)?;
            assert!(
                (actual - f32::from_bits(stock)).abs() <= 1e-5,
                "I/O space {space} lane {index}: {actual} versus {}",
                f32::from_bits(stock)
            );
            hex.push(format!("{:08X}", actual.to_bits()));
        }
        println!("{key}{}", hex.join(":"));
    }
    assert!(rows.next().is_none());
    Ok(())
}
