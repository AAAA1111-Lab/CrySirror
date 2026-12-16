// SPDX-License-Identifier: MPL-2.0
//! Unity 2017 detached/local ViewID lifetime and lookup.
use super::{VIEW_ID, on, put, view_id};
use crate::native::{R, Shared, host, lock, world::legacy_views::ViewId};
use crysirror_dotnet::clr::{Runtime, Value};

const TYPE: &str = "UnityEngine.NetworkView";
const MESSAGE_INFO: &str = "UnityEngine.NetworkMessageInfo";

fn value(e: &crate::native::Engine, vm: &mut Runtime, raw: ViewId) -> R<Value> {
    let ty = e.managed_type(vm, VIEW_ID)?;
    let Value::Struct(mut struct_value) = vm.default_value(&ty)? else {
        return Err(host("NetworkViewID isn't a value type"));
    };
    for field in vm.instance_fields(&ty)? {
        let index = match vm
            .assembly(field.assembly)?
            .field(field.token)?
            .name
            .as_str()
        {
            "a" => 0,
            "b" => 1,
            "c" => 2,
            _ => continue,
        };
        struct_value.fields.insert(field, Value::I32(raw[index]));
    }
    Ok(Value::Struct(struct_value))
}

fn describe([prefix, id, kind]: ViewId) -> String {
    if kind == 1 {
        format!("SceneID: {} Level Prefix: {}", id as u32, prefix as u32)
    } else {
        format!("AllocatedID: {}", id as u32)
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if let Ok(mut world) = e.world() {
        world.legacy_views.get_or_insert_with(Default::default);
    }

    // Installed ABI: instance out; then two static wrappers with explicit byrefs.
    on(
        vm,
        e,
        TYPE,
        &["Internal_GetViewID"],
        1,
        false,
        |e, vm, a| {
            let raw = {
                let w = e.world()?;
                w.legacy_view_id(w.id(&a[0])?)?
            };
            let result = value(e, vm, raw)?;
            put(vm, &a[1], result)?;
            Ok(None)
        },
    );
    on(
        vm,
        e,
        TYPE,
        &["INTERNAL_CALL_Internal_SetViewID"],
        2,
        true,
        |e, vm, a| {
            let raw = view_id(vm, &a[1])?;
            let mut w = e.world()?;
            let target = w.id(&a[0])?;
            w.set_legacy_view_id(target, raw)?;
            Ok(None)
        },
    );
    on(vm, e, TYPE, &["INTERNAL_CALL_Find"], 1, true, |e, vm, a| {
        let raw = view_id(vm, &a[0])?;
        let result = {
            let w = e.world()?;
            w.wrapper_opt(w.find_legacy_view(raw))
        };
        if result.is_null() {
            let mut log = lock(&e.log, "legacy NetworkView lookup diagnostics")?;
            if log.len() < 10_000 {
                log.push(format!(
                    "View ID {} not found during lookup. Strange behaviour may occur",
                    describe(raw)
                ));
            }
        }
        Ok(Some(result))
    });
    // Retail 64D780 returns CLR null, not an inactive/destroyed Unity Object
    // and not the first live NetworkView registered under the unassigned ID.
    // The managed getter logs the misuse before entering this instance icall.
    on(
        vm,
        e,
        MESSAGE_INFO,
        &["NullNetworkView"],
        0,
        false,
        |_, _, _| Ok(Some(Value::Null)),
    );
}

#[cfg(test)]
#[test]
#[ignore = "Requires retail UNITY_MODULES_2017 and UNITY_LEGACY_VIEW_ID_DIRECTORY outputs"]
fn ec2017_legacy_view_id_activation_registry_matches_retail() -> anyhow::Result<()> {
    use super::super::core;
    use crate::native::{bind, lifecycle, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf};

    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let oracle =
        PathBuf::from(env::var_os("UNITY_LEGACY_VIEW_ID_DIRECTORY").context("oracle directory")?);
    let dll = fs::read(dir.join("UnityEngine.CoreModule.dll"))?;
    let make_engine = || -> anyhow::Result<_> {
        let mut vm = Runtime::with_game_config(Default::default());
        let module = vm.load_assembly(&dll)?;
        let e = session::empty_engine(super::VERSION, [640, 480]);
        bind::install(&mut vm, &e);
        let ty = vm.find_type(module, TYPE)?;
        {
            let mut w = e.world()?;
            let scene = w.new_scene("root", "", -1);
            w.scene_mut(scene).unwrap().loaded = true;
            w.active_scene = scene;
        }
        Ok((vm, module, e, ty))
    };
    let null = [0, 0, 0];
    let scene = [2, 777, 1];
    let scene2 = [3, 777, 1];
    let future = [8, 777, 1];
    let another_id = [9, 777, 1];
    let allocated = [0, 9, 0];
    let alloc2 = [10, 109, 0];
    let custom = [i32::MIN, -1, 17];
    for branch in [
        "view-id-retail.txt",
        "view-order-retail.txt",
        "view-clone-extra-retail.txt",
        "view-enable-retail.txt",
    ] {
        let (mut vm, module, e, ty) = make_engine()?;
        let new_go = |vm: &mut Runtime, name| core::create_game_object(&e, vm, None, name, false);
        let add = |vm: &mut Runtime, go| core::add_component(&e, vm, go, &ty);
        let call = |vm: &mut Runtime, name, n, args: &[Value]| -> anyhow::Result<Option<Value>> {
            let method = vm.find_method(module, TYPE, name, n)?;
            Ok(vm.invoke(method, args)?)
        };
        let get = |vm: &mut Runtime, id| -> anyhow::Result<ViewId> {
            let o = e.world()?.wrapper(id)?;
            let v = call(vm, "get_viewID", 0, &[o])?.context("NetworkView.viewID")?;
            Ok(view_id(vm, &v)?)
        };
        let set = |vm: &mut Runtime, id, raw| -> anyhow::Result<()> {
            let o = e.world()?.wrapper(id)?;
            let v = value(&e, vm, raw)?;
            call(vm, "set_viewID", 1, &[o, v])?;
            Ok(())
        };
        let find = |vm: &mut Runtime, raw| -> anyhow::Result<String> {
            let v = value(&e, vm, raw)?;
            let result = vm
                .invoke_static(module, TYPE, "Find", &[v])?
                .context("NetworkView.Find")?;
            if result.is_null() {
                return Ok("null".into());
            }
            let w = e.world()?;
            Ok(w.obj(w.owner(w.id(&result)?)?)?.name.clone())
        };
        let names = |vm: &mut Runtime, ids: &[ViewId]| -> anyhow::Result<String> {
            let mut out = Vec::new();
            for id in ids {
                out.push(find(vm, *id)?);
            }
            Ok(out.join(" "))
        };
        let alloc = |vm: &mut Runtime, id| -> anyhow::Result<String> { Ok(describe(get(vm, id)?)) };
        let clone = |vm: &mut Runtime, root, name: &str| -> anyhow::Result<i32> {
            let v = e.world()?.wrapper(root)?;
            let copy = core::clone_object(&e, vm, &v, None)?;
            let mut w = e.world()?;
            let copy = w.id(&copy)?;
            let go = w.owner(copy)?;
            let id = w
                .go(go)?
                .components
                .iter()
                .copied()
                .find(|&c| w.obj(c).is_ok_and(|o| o.class == 148))
                .context("cloned view")?;
            w.obj_mut(go)?.name = name.to_owned();
            Ok(id)
        };
        let destroy_deferred = |vm: &mut Runtime, id, delay| -> anyhow::Result<()> {
            let wrapper = e.world()?.wrapper(id)?;
            vm.invoke_static(
                module,
                "UnityEngine.Object",
                "Destroy",
                &[wrapper, Value::F32(delay)],
            )?;
            Ok(())
        };
        let ga = new_go(&mut vm, "aaa")?;
        let gb = new_go(&mut vm, "bbb")?;
        let a = add(&mut vm, ga)?;
        let b = add(&mut vm, gb)?;
        let mut rows = Vec::new();
        match branch {
            "view-id-retail.txt" => {
                rows.push(format!(
                    "default {} {} {}",
                    alloc(&mut vm, a)?,
                    alloc(&mut vm, b)?,
                    names(&mut vm, &[null, allocated, scene])?
                ));
                set(&mut vm, a, scene)?;
                rows.push(format!(
                    "scene {} {}",
                    alloc(&mut vm, a)?,
                    names(&mut vm, &[scene, scene2])?
                ));
                set(&mut vm, b, scene)?;
                rows.push(format!(
                    "collision {} {} {}",
                    alloc(&mut vm, a)?,
                    alloc(&mut vm, b)?,
                    find(&mut vm, scene)?
                ));
                set(&mut vm, a, allocated)?;
                rows.push(format!(
                    "allocated {} {} {}",
                    alloc(&mut vm, a)?,
                    alloc(&mut vm, b)?,
                    names(&mut vm, &[scene, allocated])?
                ));
                set(&mut vm, b, alloc2)?;
                rows.push(format!(
                    "allocated2 {} {}",
                    alloc(&mut vm, b)?,
                    find(&mut vm, alloc2)?
                ));
                set(&mut vm, b, scene2)?;
                rows.push(format!(
                    "move {} {} {}",
                    alloc(&mut vm, a)?,
                    alloc(&mut vm, b)?,
                    names(&mut vm, &[scene, scene2, allocated, alloc2])?
                ));
                set(&mut vm, a, null)?;
                rows.push(format!(
                    "unassigned {} {}",
                    alloc(&mut vm, a)?,
                    names(&mut vm, &[null, allocated])?
                ));
                lifecycle::destroy_now(&e, &mut vm, gb)?;
                rows.push(format!("destroy {}", find(&mut vm, scene2)?));
            }
            "view-order-retail.txt" => {
                rows.push(format!("default {}", find(&mut vm, null)?));
                for (name, steps) in [
                    ("assign_reverse", vec![(b, scene), (a, scene)]),
                    ("store_same", vec![(a, scene)]),
                    ("move_back", vec![(a, scene2), (a, scene)]),
                ] {
                    for (id, raw) in steps {
                        set(&mut vm, id, raw)?;
                    }
                    rows.push(format!("{name} {}", find(&mut vm, scene)?));
                }
                for (name, go, active) in [
                    ("disable_first", ga, false),
                    ("disable_both", gb, false),
                    ("enable_second", gb, true),
                    ("enable_first", ga, true),
                ] {
                    core::set_active(&e, &mut vm, go, active)?;
                    rows.push(format!("{name} {}", find(&mut vm, scene)?));
                }
                let gc = new_go(&mut vm, "ccc")?;
                core::set_active(&e, &mut vm, gc, false)?;
                let c = add(&mut vm, gc)?;
                set(&mut vm, c, scene)?;
                rows.push(format!("inactive_add {}", find(&mut vm, scene)?));
                core::set_active(&e, &mut vm, gc, true)?;
                rows.push(format!("activate_tail {}", find(&mut vm, scene)?));
                let cl = clone(&mut vm, ga, "clone")?;
                rows.push(format!(
                    "clone {} {}",
                    alloc(&mut vm, cl)?,
                    names(&mut vm, &[scene, null])?
                ));
                let cl_go = e.world()?.owner(cl)?;
                destroy_deferred(&mut vm, cl_go, 0.0)?;
                let cl_value = get(&mut vm, cl)?;
                rows.push(format!("destroy_deferred {}", find(&mut vm, cl_value)?));
                for (name, go) in [("remove_first", ga), ("remove_second", gb)] {
                    lifecycle::destroy_now(&e, &mut vm, go)?;
                    rows.push(format!("{name} {}", find(&mut vm, scene)?));
                }
                set(&mut vm, c, custom)?;
                rows.push(format!(
                    "full_id {} {}",
                    alloc(&mut vm, c)?,
                    names(&mut vm, &[custom, [1, -1, 17], [i32::MIN, -1, 0]])?
                ));
                {
                    let mut w = e.world()?;
                    let another = w.new_scene("another", "", -1);
                    w.set_scene_recursive(gc, another)?;
                }
                rows.push(format!("move_scene {}", find(&mut vm, custom)?));
                {
                    let mut w = e.world()?;
                    w.active_scene = w.go(gc)?.scene;
                }
                rows.push(format!("active_scene {}", find(&mut vm, custom)?));
                set(&mut vm, c, scene)?;
                rows.push(format!(
                    "prefix {} {}",
                    alloc(&mut vm, c)?,
                    names(&mut vm, &[scene, future])?
                ));
                set(&mut vm, c, another_id)?;
                rows.push(format!(
                    "prefix_override {} {}",
                    alloc(&mut vm, c)?,
                    names(&mut vm, &[another_id, future])?
                ));
                lifecycle::destroy_now(&e, &mut vm, c)?;
                let exists = e.world()?.obj(gc).is_ok();
                rows.push(format!(
                    "remove_component {} {}",
                    find(&mut vm, another_id)?,
                    if exists { "True" } else { "False" }
                ));
            }
            "view-enable-retail.txt" => {
                let set_enabled = |vm: &mut Runtime, id, enabled| -> anyhow::Result<()> {
                    let method =
                        vm.find_method(module, "UnityEngine.Behaviour", "set_enabled", 1)?;
                    let wrapper = e.world()?.wrapper(id)?;
                    vm.invoke(method, &[wrapper, Value::I32(i32::from(enabled))])?;
                    Ok(())
                };
                set(&mut vm, a, scene)?;
                set(&mut vm, b, scene)?;
                rows.push(format!("initial {}", find(&mut vm, scene)?));
                for (name, id, enabled) in [
                    ("disable_first", a, false),
                    ("disable_both", b, false),
                    ("enable_second", b, true),
                    ("enable_first", a, true),
                ] {
                    set_enabled(&mut vm, id, enabled)?;
                    rows.push(format!("{name} {}", find(&mut vm, scene)?));
                }
                let root = new_go(&mut vm, "root")?;
                core::set_active(&e, &mut vm, root, false)?;
                let first = new_go(&mut vm, "first")?;
                let second = new_go(&mut vm, "second")?;
                let child = new_go(&mut vm, "child")?;
                {
                    let mut w = e.world()?;
                    for (go, parent) in [(second, root), (first, root), (child, second)] {
                        let (go, parent) = (w.transform_of(go)?, w.transform_of(parent)?);
                        w.set_parent(go, Some(parent), false)?;
                    }
                }
                let f = add(&mut vm, first)?;
                let s = add(&mut vm, second)?;
                let c = add(&mut vm, child)?;
                let active = [0, 150, 0];
                for id in [f, s, c] {
                    set(&mut vm, id, active)?;
                }
                core::set_active(&e, &mut vm, root, true)?;
                rows.push(format!("hierarchy {}", find(&mut vm, active)?));
                lifecycle::destroy_now(&e, &mut vm, s)?;
                rows.push(format!(
                    "remove_parent_component {}",
                    find(&mut vm, active)?
                ));
                lifecycle::destroy_now(&e, &mut vm, child)?;
                rows.push(format!("remove_child {}", find(&mut vm, active)?));
            }
            _ => {
                let tf = |b| if b { "True" } else { "False" };
                let av = e.world()?.wrapper(a)?;
                let at = {
                    let w = e.world()?;
                    w.wrapper(w.transform_of(ga)?)?
                };
                rows.push(format!("fresh {}", find(&mut vm, null)?));
                let zn = clone(&mut vm, gb, "zero-clone")?;
                rows.push(format!(
                    "clone_zero {} {}",
                    alloc(&mut vm, zn)?,
                    find(&mut vm, null)?
                ));
                set(&mut vm, a, scene)?;
                call(&mut vm, "set_observed", 1, &[av.clone(), at])?;
                call(&mut vm, "set_group", 1, &[av.clone(), Value::I32(31)])?;
                call(&mut vm, "set_stateSynchronization", 1, &[av, Value::I32(2)])?;
                let ca = clone(&mut vm, ga, "scene-clone")?;
                let ca_id = get(&mut vm, ca)?;
                rows.push(format!(
                    "clone_scene {} {}",
                    describe(ca_id),
                    names(&mut vm, &[ca_id, scene])?
                ));
                let (ca_go, ca_value, ca_transform) = {
                    let w = e.world()?;
                    let go = w.owner(ca)?;
                    (go, w.wrapper(ca)?, w.transform_of(go)?)
                };
                let gr = call(&mut vm, "get_group", 0, &[ca_value.clone()])?
                    .context("clone group")?
                    .as_i32()?;
                let st = call(&mut vm, "get_stateSynchronization", 0, &[ca_value.clone()])?
                    .context("clone state")?
                    .as_i32()?;
                let ob =
                    call(&mut vm, "get_observed", 0, &[ca_value])?.context("clone observed")?;
                let same = e.world()?.id(&ob)? == ca_transform;
                rows.push(format!("clone_other {gr} {st} {}", tf(same)));
                destroy_deferred(&mut vm, ca_go, 0.0)?;
                let (dead_go, dead_view) = {
                    let w = e.world()?;
                    (w.obj(ca_go).is_err(), w.obj(ca).is_err())
                };
                rows.push(format!(
                    "deferred_0 {} {} {}",
                    tf(dead_go),
                    tf(dead_view),
                    find(&mut vm, ca_id)?
                ));
                let cb = clone(&mut vm, ga, "scene-clone8")?;
                let cb_id = get(&mut vm, cb)?;
                rows.push(format!(
                    "clone_prefix {} {}",
                    describe(cb_id),
                    names(&mut vm, &[cb_id, scene])?
                ));
                let id23 = [3, 23, 0];
                set(&mut vm, b, id23)?;
                let cc = clone(&mut vm, gb, "allocated-clone")?;
                let cc_id = get(&mut vm, cc)?;
                rows.push(format!(
                    "clone_alloc {} {}",
                    describe(cc_id),
                    find(&mut vm, cc_id)?
                ));
                let cd = clone(&mut vm, a, "component-clone")?;
                let cd_id = get(&mut vm, cd)?;
                rows.push(format!(
                    "clone_component {} {}",
                    describe(cd_id),
                    find(&mut vm, cd_id)?
                ));
                let parent = new_go(&mut vm, "parent")?;
                core::set_active(&e, &mut vm, parent, false)?;
                {
                    let mut w = e.world()?;
                    let target = w.transform_of(ga)?;
                    let pt = w.transform_of(parent)?;
                    w.set_parent(target, Some(pt), false)?;
                }
                rows.push(format!("reparent_off {}", find(&mut vm, scene)?));
                {
                    let mut w = e.world()?;
                    let target = w.transform_of(ga)?;
                    w.set_parent(target, None, false)?;
                }
                rows.push(format!("reparent_on {}", find(&mut vm, scene)?));
                destroy_deferred(&mut vm, a, 0.0)?;
                let dead = e.world()?.obj(a).is_err();
                rows.push(format!(
                    "defer_component {} {}",
                    tf(dead),
                    find(&mut vm, scene)?
                ));
                destroy_deferred(&mut vm, gb, 2.0)?;
                let dead = e.world()?.obj(b).is_err();
                rows.push(format!("defer_later {} {}", tf(dead), find(&mut vm, id23)?));
                lifecycle::destroy_now(&e, &mut vm, gb)?;
                rows.push(format!("remove_alloc {}", find(&mut vm, id23)?));
                let gx = new_go(&mut vm, "x")?;
                let gy = new_go(&mut vm, "y")?;
                let x = add(&mut vm, gx)?;
                let y = add(&mut vm, gy)?;
                let unusual = [4, 20, 0];
                set(&mut vm, x, unusual)?;
                set(&mut vm, y, unusual)?;
                destroy_deferred(&mut vm, gx, 0.0)?;
                core::set_active(&e, &mut vm, gx, false)?;
                core::set_active(&e, &mut vm, gx, true)?;
                rows.push(format!("defer_reactivate {}", find(&mut vm, unusual)?));
                core::set_active(&e, &mut vm, gy, false)?;
                rows.push(format!("defer_both {}", find(&mut vm, unusual)?));
                let hole = new_go(&mut vm, "inactive")?;
                core::set_active(&e, &mut vm, hole, false)?;
                let hid = add(&mut vm, hole)?;
                let hid_id = [6, 99, 0];
                set(&mut vm, hid, hid_id)?;
                rows.push(format!(
                    "inactive_view_reads {} {}",
                    alloc(&mut vm, hid)?,
                    find(&mut vm, hid_id)?
                ));
                core::set_active(&e, &mut vm, hole, true)?;
                rows.push(format!(
                    "active_view_reads {} {}",
                    alloc(&mut vm, hid)?,
                    find(&mut vm, hid_id)?
                ));
                lifecycle::run_destroys(&e, &mut vm)?;
                assert!(e.world()?.obj(a).is_err());
                assert!(e.world()?.obj(ca_go).is_err());
                assert!(e.world()?.obj(gx).is_err());
            }
        }
        let expected = fs::read_to_string(oracle.join(branch))?;
        let expected = expected
            .lines()
            .filter(|l| !l.starts_with("allocate "))
            .collect::<Vec<_>>();
        assert_eq!(rows, expected, "{branch}");
    }
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "Requires retail UNITY_MODULES_2017 and UNITY_LEGACY_VIEW_ID_DIRECTORY outputs"]
fn ec2017_legacy_network_message_view_matches_retail() -> anyhow::Result<()> {
    use super::super::core;
    use crate::native::{bind, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf};

    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let oracle =
        PathBuf::from(env::var_os("UNITY_LEGACY_VIEW_ID_DIRECTORY").context("oracle directory")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let module = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine(super::VERSION, [640, 480]);
    bind::install(&mut vm, &e);
    {
        let mut w = e.world()?;
        let scene = w.new_scene("root", "", -1);
        w.scene_mut(scene).unwrap().loaded = true;
        w.active_scene = scene;
    }
    let view_type = vm.find_type(module, TYPE)?;
    let info_type = vm.find_type(module, MESSAGE_INFO)?;
    let getter = vm.find_method(module, MESSAGE_INFO, "get_networkView", 0)?;
    let setter = vm.find_method(module, TYPE, "set_viewID", 1)?;
    let go = core::create_game_object(&e, &mut vm, None, "view", false)?;
    let view = core::add_component(&e, &mut vm, go, &view_type)?;
    let wrapper = e.world()?.wrapper(view)?;
    let unassigned = value(&e, &mut vm, [0, 0, 0])?;
    let before = vm
        .invoke_static(module, TYPE, "Find", &[unassigned])?
        .context("unassigned lookup")?;
    let identity = wrapper.as_object()?;
    let same_view = |o: &Value| o.as_object().ok() == Some(identity);
    let cs_bool = |v: bool| if v { "True" } else { "False" };
    let default = vm.default_value(&info_type)?;
    let first = vm
        .invoke(getter.clone(), &[default.clone()])?
        .context("default info getter")?;
    let second = vm
        .invoke(getter.clone(), &[default.clone()])?
        .context("second default info getter")?;
    let mut rows = vec![format!("before {}", cs_bool(same_view(&before)))];
    let flags = |vm: &mut Runtime, v: &Value| -> anyhow::Result<String> {
        let eq = vm
            .invoke_static(
                module,
                "UnityEngine.Object",
                "op_Equality",
                &[v.clone(), Value::Null],
            )?
            .context("UnityEngine.Object equality")?;
        let clr_null = matches!(v, Value::Null);
        Ok(format!(
            "{} {} {}",
            cs_bool(eq.as_i32()? != 0),
            cs_bool(clr_null),
            if clr_null { "null" } else { "NetworkView" },
        ))
    };
    rows.push(format!(
        "default {} {}",
        flags(&mut vm, &first)?,
        cs_bool(matches!(first, Value::Null) && matches!(second, Value::Null)),
    ));
    let Value::Struct(mut assigned) = default else {
        anyhow::bail!("NetworkMessageInfo isn't a value type");
    };
    let id_field = vm
        .instance_fields(&info_type)?
        .into_iter()
        .find(|f| {
            vm.assembly(f.assembly)
                .and_then(|a| a.field(f.token))
                .is_ok_and(|f| f.name == "m_ViewID")
        })
        .context("NetworkMessageInfo.m_ViewID")?;
    let id = value(&e, &mut vm, [5, 17, 1])?;
    assigned.fields.insert(id_field, id.clone());
    let assigned = Value::Struct(assigned);
    let missing = vm
        .invoke(getter.clone(), &[assigned.clone()])?
        .context("missing info getter")?;
    rows.push(format!("missing {}", flags(&mut vm, &missing)?));
    vm.invoke(setter, &[wrapper.clone(), id])?;
    let found = vm
        .invoke(getter.clone(), &[assigned.clone()])?
        .context("found info getter")?;
    rows.push(format!("found {}", cs_bool(same_view(&found))));
    vm.invoke_static(module, "UnityEngine.Object", "DestroyImmediate", &[wrapper])?;
    let removed = vm
        .invoke(getter.clone(), &[assigned])?
        .context("removed info getter")?;
    rows.push(format!("removed {}", flags(&mut vm, &removed)?));

    let expected = fs::read_to_string(oracle.join("view-info-retail.txt"))?;
    assert_eq!(
        rows.join("\n"),
        expected.lines().collect::<Vec<_>>().join("\n")
    );
    assert!(
        lock(&e.log, "legacy NetworkMessageInfo diagnostics")?
            .iter()
            .any(|line| line
                .contains("No NetworkView is assigned to this NetworkMessageInfo object."))
    );
    Ok(())
}
