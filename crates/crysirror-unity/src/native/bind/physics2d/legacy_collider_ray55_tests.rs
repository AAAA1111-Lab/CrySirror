// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::Context;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "official Win64 Unity 5.5.6f1 Collider2D CPU query oracle; UNITY_555_COLLIDER_RAY_ORACLE"]
fn unity_555_collider_raycast_direct_buffer_matches_stock() -> anyhow::Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_555_COLLIDER_RAY_ORACLE").context("stock Win64 fixture")?,
    );
    let directory = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let expected = fs::read_to_string(fixture.join("ray-markers.txt"))?;
    let mut rows = expected.lines();
    let mut vm = Runtime::with_game_config(Default::default());
    let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    assert!(!exact_abi(&vm, &e));
    vm.load_assembly(&fs::read(directory.join("mscorlib.dll"))?)?;
    vm.load_assembly(&fs::read(directory.join("UnityEngine.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(directory.join("Assembly-CSharp.dll"))?)?;
    for (version, target) in [("5.5.6f1", Some(5)), ("5.5.7f1", Some(19))] {
        let wrong = crate::native::session::empty_engine_for_target(version, [80, 45], target);
        assert!(!exact_abi(&vm, &wrong));
    }
    assert!(exact_abi(&vm, &e));
    let scene = e.world()?.new_scene("Legacy ray", "LegacyRay.unity", 0);
    e.world()?.active_scene = scene;
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, LEAF, 7, true));
    assert!(!vm.has_any_binding(OWNER, "INTERNAL_CALL_Cast", 5, true));
    vm.invoke_static(probe, "LifecycleSmoke", "Setup", &[])?;
    let source = vm
        .invoke_static(probe, "LifecycleSmoke", "Source", &[])?
        .context("ray source")?;
    let sibling = vm
        .invoke_static(probe, "LifecycleSmoke", "Sibling", &[])?
        .context("sibling")?;
    let mut equal_coords = 0;
    let mut total_coords = 0;
    let mut max_delta = 0.0f32;
    for case in (0..=20).chain(29..=34) {
        let array = vm
            .invoke_static(probe, "LifecycleSmoke", "Buffer", &[Value::I32(case)])?
            .context("caller buffer")?;
        let canaries = vm.array_values(&array)?;
        let count = vm
            .invoke_static(
                probe,
                "LifecycleSmoke",
                "Ray",
                &[Value::I32(case), array.clone()],
            )?
            .context("ray count")?
            .as_i32()?;
        let values = vm.array_values(&array)?;
        assert_eq!(values.len(), canaries.len(), "resized caller result buffer");
        let written = usize::try_from(count)?;
        assert!(written <= values.len());
        assert_eq!(
            &values[written..],
            &canaries[written..],
            "wrote outside the reported result prefix"
        );
        let header = format!("CRYSCOL2D55:H:{case}:{count}:{}", values.len());
        assert_eq!(header, rows.next().context("stock ray header")?);
        println!("{header}");
        for (slot, hit) in values.iter().enumerate() {
            let c = member(&vm, hit, "m_Collider")?;
            let name = if c.is_null() {
                "none".to_owned()
            } else if c == source {
                "own".to_owned()
            } else if c == sibling {
                "sibling".to_owned()
            } else {
                let world = e.world()?;
                world.obj(world.owner(world.id(&c)?)?)?.name.clone()
            };
            let numbers = [
                f32_arg(&member(&vm, hit, "m_Distance")?)?,
                f32_arg(&member(&vm, hit, "m_Fraction")?)?,
            ];
            let mut lanes = numbers.to_vec();
            for field in ["m_Point", "m_Normal", "m_Centroid"] {
                let v = member(&vm, hit, field)?;
                lanes.extend(e.layouts.vec2(&mut vm, &v)?.to_array());
            }
            let key = format!("CRYSCOL2D55:P:{case}:{slot}:{name}:");
            let expected = rows
                .next()
                .context("stock result slot")?
                .strip_prefix(&key)
                .with_context(|| format!("unexpected stock result for {key}"))?;
            let encoded = lanes
                .iter()
                .map(|v| format!("{:08X}", v.to_bits()))
                .collect::<Vec<_>>()
                .join(":");
            println!("{key}{encoded}");
            let bits = expected
                .split(':')
                .map(|u| u32::from_str_radix(u, 16))
                .collect::<Result<Vec<_>, _>>()?;
            assert_eq!(lanes.len(), bits.len());
            for (value, expected) in lanes.into_iter().zip(bits) {
                let delta = (value - f32::from_bits(expected)).abs();
                assert!(
                    delta <= 1e-5,
                    "{key} {value} versus {:?}",
                    f32::from_bits(expected)
                );
                equal_coords += usize::from(value.to_bits() == expected);
                total_coords += 1;
                max_delta = max_delta.max(delta);
            }
        }
    }
    assert!(rows.next().is_none());
    println!(
        "numeric lanes: {equal_coords}/{total_coords} bit identical; max abs delta {max_delta}"
    );
    Ok(())
}
