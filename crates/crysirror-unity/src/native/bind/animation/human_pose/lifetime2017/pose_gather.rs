// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::{Context, Result};

fn euler(x: f32, y: f32, z: f32) -> Quat {
    // Unity public Euler applies Z, then X, then Y.
    Quat::from_rotation_y(y.to_radians())
        * Quat::from_rotation_x(x.to_radians())
        * Quat::from_rotation_z(z.to_radians())
}

// (public HumanBodyBones role, parent slot, authored local position).
// Matches the independent stock-authored fixture hierarchy, in input slot order.
fn fixture(v: usize) -> [(i32, usize, [f32; 3]); 23] {
    let second = v == 1;
    [
        (-1, 0, [0.; 3]),
        (
            0,
            0,
            if second {
                [0.04, 1.25, -0.03]
            } else {
                [0., 1., 0.]
            },
        ),
        (7, 1, [0., if second { 0.23 } else { 0.17 }, 0.]),
        (8, 2, [0., 0.21, 0.]),
        (54, 3, [0., 0.13, 0.]),
        (9, 4, [0., 0.12, 0.]),
        (
            10,
            5,
            if second {
                [0., 0.17, 0.02]
            } else {
                [0., 0.13, 0.]
            },
        ),
        (11, 4, [-0.15, 0.04, 0.]),
        (13, 7, [-0.15 * 0.56, 0., 0.]),
        (15, 8, [-0.15 * 2.05, 0., 0.]),
        (17, 9, [-0.15 * 1.65, 0., 0.]),
        (12, 4, [0.15, 0.04, 0.]),
        (14, 11, [0.15 * 0.56, 0., 0.]),
        (16, 12, [0.15 * 2.05, 0., 0.]),
        (18, 13, [0.15 * 1.65, 0., 0.]),
        (1, 1, [-0.15, -0.06, 0.]),
        (3, 15, [0., -0.44, 0.01]),
        (5, 16, [0., -0.41, -0.01]),
        (19, 17, [0., -0.045, 0.13]),
        (2, 1, [0.15, -0.06, 0.]),
        (4, 19, [0., -0.44, 0.01]),
        (6, 20, [0., -0.41, -0.01]),
        (20, 21, [0., -0.045, 0.13]),
    ]
}

#[test]
#[ignore = "requires installed Unity 2017.4.24f1 AnimationModule"]
fn installed_ec_2017_human_pose_input_gather_matches_two_original_rigs() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for dll in ["mscorlib", "UnityEngine.CoreModule"] {
        vm.load_assembly(&std::fs::read(dir.join(format!("{dll}.dll")))?)?;
    }
    let asm = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.AnimationModule.dll"))?)?;
    let e = session::empty_engine("2017.4.24f1", [640, 480]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Fixture", "Fixture.unity", 0);
    e.world()?.active_scene = scene;
    let avatar_type = vm.find_type(asm, "UnityEngine.Avatar")?;
    let handler_type = vm.find_type(asm, POSE)?;
    let constructor = vm.find_method(asm, POSE, ".ctor", 2)?;
    let dispose = vm.find_method(asm, POSE, "Dispose", 0)?;
    let reference = include_str!("../../../../../../tests/fixtures/LegacyHumanPoseGather2017.txt");
    let mut tested = 0;
    for variant in [0, 1] {
        let rows = fixture(variant);
        let mut ids = Vec::new();
        let mut roles = Vec::new();
        let mut paths = Vec::<String>::new();
        for (role, parent, pos) in rows {
            let name = if role == -1 {
                format!("root-{variant}")
            } else {
                format!("bone-{role}")
            };
            let go = bind::core::create_game_object(&e, &mut vm, None, &name, false)?;
            let id = e.world()?.transform_of(go)?;
            if role != -1 {
                e.world()?.set_parent(id, Some(ids[parent]), false)?;
            }
            let p = if role == -1 {
                String::new()
            } else if paths[parent].is_empty() {
                name
            } else {
                format!("{}/{}", paths[parent], name)
            };
            e.world()?.tr_mut(id)?.position = Vec3::from_array(pos);
            ids.push(id);
            roles.push(role);
            paths.push(p);
        }
        if variant == 1 {
            // Stock fixture was built with these nonunit authored scales.
            let mut w = e.world()?;
            w.tr_mut(ids[0])?.scale = Vec3::splat(1.2);
            w.tr_mut(ids[6])?.scale = Vec3::new(1.03, 0.95, 1.07);
        }
        let mut source = Fields::default();
        let keys: Vec<_> = paths.iter().map(|p| F::Int(i64::from(crc32(p)))).collect();
        props::set_field(
            &mut source,
            "m_Avatar.m_AvatarSkeleton.data.m_ID",
            F::Array(keys.clone()),
        );
        props::set_field(
            &mut source,
            "m_Avatar.m_HumanSkeletonIndexArray",
            F::Array((1..23).map(F::Int).collect()),
        );
        props::set_field(
            &mut source,
            "m_TOS",
            F::Array(
                paths
                    .into_iter()
                    .zip(keys)
                    .map(|(p, k)| {
                        F::Struct(Fields(vec![
                            ("first".into(), k),
                            ("second".into(), F::String(p)),
                        ]))
                    })
                    .collect(),
            ),
        );
        let avatar = vm.new_object(&avatar_type)?;
        material::new_asset(
            &e,
            &mut vm,
            avatar,
            90,
            "fixture authored path projection",
            source,
        )?;
        let new = |vm: &mut Runtime, root| -> Result<(Value, isize)> {
            let managed_root = e.world()?.wrapper(root)?;
            let this = Value::Object(vm.new_object(&handler_type)?);
            vm.invoke(
                constructor.clone(),
                &[this.clone(), Value::Object(avatar), managed_root],
            )?;
            let ptr = vm.get_field(this.as_object()?, "m_Ptr")?.as_native_int()?;
            Ok((this, ptr))
        };
        let (h, k) = new(&mut vm, ids[0])?;
        let check = |k, stage: &str| -> Result<usize> {
            let w = e.world()?;
            let mut r = e.animators()?;
            let h = r.poses_2017.get_mut(&k).context("owned source")?;
            let links = h.transforms.clone();
            let actual = h.gather_sources(&w)?;
            assert_eq!(actual.len(), 23);
            let mut count = 0;
            for line in reference.lines() {
                let mut words = line.split_ascii_whitespace();
                assert_eq!(words.next(), Some("local"));
                if words.next().context("variant")?.parse::<usize>()? != variant {
                    continue;
                }
                if words.next() != Some(stage) {
                    continue;
                }
                let i = words.next().context("slot")?.parse::<usize>()?;
                let role = words.next().context("role")?;
                let linked = if role == "null" {
                    None
                } else if role == "root" {
                    links[0]
                } else {
                    Some(
                        ids[roles
                            .iter()
                            .position(|&n| n.to_string() == role)
                            .context("role id")?],
                    )
                };
                assert_eq!(links[i], linked, "{line}");
                let target = words
                    .next()
                    .context("values")?
                    .split(',')
                    .map(str::parse::<f32>)
                    .collect::<std::result::Result<Vec<_>, _>>()?;
                let observed = actual[i];
                let mut actual = observed.translation.to_array().to_vec();
                actual.extend(observed.rotation.to_array());
                actual.extend(observed.scale.to_array());
                assert_eq!(actual.len(), target.len());
                for (a, b) in actual.into_iter().zip(target) {
                    assert!((a - b).abs() < 2e-6, "{line}: {a} vs {b}");
                }
                count += 1;
            }
            Ok(count)
        };
        tested += check(k, "rest")?;
        let limb = if variant == 0 { 9 } else { 20 };
        {
            let mut w = e.world()?;
            let root = w.tr_mut(ids[0])?;
            root.position = Vec3::new(3. + variant as f32, -2., 1.);
            root.rotation = euler(15. + 8. * variant as f32, 37., -14.);
            let hips = w.tr_mut(ids[1])?;
            hips.position += Vec3::new(-0.4, 0.2, 0.3);
            hips.rotation = euler(22. + 7. * variant as f32, 19., -24.);
            let limb = w.tr_mut(ids[limb])?;
            limb.rotation = euler(35. + 10. * variant as f32, -7., 48.);
            limb.scale = Vec3::new(0.7, 1.2, 1.4);
        }
        tested += check(k, "moved")?;
        {
            let mut w = e.world()?;
            let go = w.tr(ids[limb])?.go;
            w.obj_mut(go)?.name = "renamed-after-handler-construction".into();
            w.tr_mut(ids[limb])?.position += Vec3::new(0.06, -0.017, 0.05);
        }
        tested += check(k, "renamed")?;
        let empty = bind::core::create_game_object(&e, &mut vm, None, "empty-target", false)?;
        let target = e.world()?.transform_of(empty)?;
        {
            let mut w = e.world()?;
            let t = w.tr_mut(target)?;
            t.position = Vec3::new(variant as f32 + 1., 0.75, -0.3);
            t.rotation = euler(37., 9., -17.);
        }
        let (blank, k2) = new(&mut vm, target)?;
        tested += check(k2, "fallback")?;
        vm.invoke(dispose.clone(), &[blank])?;
        vm.invoke(dispose.clone(), &[h])?;
    }
    assert_eq!(tested, 184, "2 original rigs × 4 source states × 23 slots");
    Ok(())
}
