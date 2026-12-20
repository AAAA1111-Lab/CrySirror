// SPDX-License-Identifier: MPL-2.0
//! Original CIL is the ABI witness. Expected geometry is authored independently.
use super::*;
use crate::native::session;
use crysirror_dotnet::clr::value::ManagedByRef;

#[test]
#[ignore = "requires an original Unity Linux Mono framework; also accepts a 2019 legacy control"]
fn unity6_rect_layout_original_property_wrappers() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_FRAMEWORK_DIR")?);
    let version = std::env::var("UNITY_FRAMEWORK_VERSION")?;
    let mut vm = Runtime::with_game_config(Default::default());
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let modern = crate::native::bind::props::mono6::pointer_abi_profile(
        &version,
        vm.assembly(a)?.module_version_id,
    );
    let e = session::empty_engine(&version, [1280, 720]);
    crate::native::bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Rects", "Rects.unity", 0);
    e.world()?.active_scene = scene;
    let pg = create_game_object(&e, &mut vm, None, "Canvas", true)?;
    let cg = create_game_object(&e, &mut vm, None, "Panel", true)?;
    let plain_go = create_game_object(&e, &mut vm, None, "Plain", false)?;
    let p = e.world()?.transform_of(pg)?;
    let c = e.world()?.transform_of(cg)?;
    let plain = e.world()?.transform_of(plain_go)?;
    e.world()?.set_parent(c, Some(p), false)?;
    let parent = e.world()?.wrapper(p)?;
    let child = e.world()?.wrapper(c)?;
    let rect_type = "UnityEngine.RectTransform";

    let call = |vm: &mut Runtime,
                class: &str,
                name: &str,
                args: &[Value]|
     -> anyhow::Result<Option<Value>> {
        let m = vm.find_method(a, class, name, args.len() - 1)?;
        assert!(
            vm.assembly(a)?.method(m.token)?.body.is_some(),
            "{name} missed original CIL"
        );
        Ok(vm.invoke(m, args)?)
    };
    let set = |vm: &mut Runtime, instance: &Value, property: &str, v: Vec2| -> anyhow::Result<()> {
        let value = e.layouts.new_vec2(vm, v)?;
        assert_eq!(
            call(
                vm,
                rect_type,
                &format!("set_{property}"),
                &[instance.clone(), value]
            )?,
            None
        );
        Ok(())
    };
    let get = |vm: &mut Runtime, instance: &Value, property: &str| -> anyhow::Result<Vec2> {
        let value = call(
            vm,
            rect_type,
            &format!("get_{property}"),
            std::slice::from_ref(instance),
        )?
        .unwrap();
        Ok(e.layouts.vec2(vm, &value)?)
    };
    let set_pos = |vm: &mut Runtime, instance: &Value, position: Vec3| -> anyhow::Result<()> {
        let pos = e.layouts.new_vec3(vm, position)?;
        assert_eq!(
            call(
                vm,
                "UnityEngine.Transform",
                "set_localPosition",
                &[instance.clone(), pos]
            )?,
            None
        );
        Ok(())
    };
    set(&mut vm, &parent, "sizeDelta", Vec2::new(200., 100.))?;
    set(&mut vm, &parent, "pivot", Vec2::new(0.25, 0.75))?;
    set_pos(&mut vm, &parent, Vec3::new(10., 20., 3.))?;
    for (name, v) in [
        ("anchorMin", Vec2::splat(0.25)),
        ("anchorMax", Vec2::splat(0.75)),
        ("pivot", Vec2::new(0.25, 0.75)),
        ("sizeDelta", Vec2::new(20., 12.)),
        ("anchoredPosition", Vec2::new(7., -4.)),
    ] {
        set(&mut vm, &child, name, v)?;
        assert_eq!(get(&mut vm, &child, name)?, v);
    }
    set_pos(&mut vm, &child, Vec3::new(32., -16.5, 4.))?;
    let verify = |vm: &mut Runtime, dim: [f32; 4], corners: [[f32; 3]; 4]| -> anyhow::Result<()> {
        let r = call(vm, rect_type, "get_rect", std::slice::from_ref(&child))?.unwrap();
        assert_eq!(e.layouts.rect(vm, &r)?, dim);
        let world = e.world()?.world_matrix(c)?;
        let [x, y, w, h] = dim;
        for (local, expected) in [
            [x, y, 0.],
            [x, y + h, 0.],
            [x + w, y + h, 0.],
            [x + w, y, 0.],
        ]
        .into_iter()
        .zip(corners)
        {
            assert_eq!(
                world.transform_point3(Vec3::from_array(local)).to_array(),
                expected
            );
        }
        Ok(())
    };
    verify(
        &mut vm,
        [-30., -46.5, 120., 62.],
        [
            [12., -43., 7.],
            [12., 19., 7.],
            [132., 19., 7.],
            [132., -43., 7.],
        ],
    )?;
    set(&mut vm, &parent, "sizeDelta", Vec2::new(300., 200.))?;
    verify(
        &mut vm,
        [-42.5, -84., 170., 112.],
        [
            [12., -93., 7.],
            [12., 19., 7.],
            [182., 19., 7.],
            [182., -93., 7.],
        ],
    )?;
    assert_eq!(
        get(&mut vm, &child, "anchoredPosition")?,
        Vec2::new(7., -4.)
    );

    if modern {
        let native = vm.find_method(a, rect_type, "get_anchorMin_Injected", 2)?;
        let v2 = vm.find_type(a, "UnityEngine.Vector2")?;
        let v3 = vm.find_type(a, "UnityEngine.Vector3")?;
        let zero2 = e.layouts.new_vec2(&mut vm, Vec2::ZERO)?;
        let zero3 = e.layouts.new_vec3(&mut vm, Vec3::ZERO)?;
        let a2 = vm.new_array(v2, vec![zero2.clone()])?;
        let _root2 = vm.root(a2)?;
        let a3 = vm.new_array(v3, vec![zero3.clone()])?;
        let _root3 = vm.root(a3)?;
        let ref2 = Value::ByRef(ManagedByRef::ArrayElement {
            array: a2,
            index: 0,
        });
        let ref3 = Value::ByRef(ManagedByRef::ArrayElement {
            array: a3,
            index: 0,
        });
        for (bad, arg) in [
            (Value::NativeInt(0), ref2.clone()),
            (Value::NativeInt(isize::MAX), ref2.clone()),
            (Value::NativeInt(plain as isize), ref2.clone()),
            (Value::NativeInt(c as isize), Value::I32(0)),
            (Value::NativeInt(c as isize), ref3),
        ] {
            assert!(vm.invoke(native.clone(), &[bad, arg]).is_err());
        }
        vm.set_field(
            child.as_object()?,
            "m_CachedPtr",
            Value::NativeInt(p as isize),
        )?;
        assert!(
            vm.invoke(native, &[Value::NativeInt(c as isize), ref2])
                .is_err()
        );
        vm.set_field(
            child.as_object()?,
            "m_CachedPtr",
            Value::NativeInt(c as isize),
        )?;
        assert_eq!(vm.array_values(&Value::Object(a2))?, vec![zero2]);
        assert_eq!(vm.array_values(&Value::Object(a3))?, vec![zero3]);
        assert_eq!(get(&mut vm, &child, "anchorMin")?, Vec2::splat(0.25));
    }
    println!("rect-layout\t{version}\toriginal CIL, actual derived layout, cache and type gates");
    Ok(())
}
