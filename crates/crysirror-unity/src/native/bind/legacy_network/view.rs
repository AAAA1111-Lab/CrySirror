// SPDX-License-Identifier: MPL-2.0
//! Locally stored legacy NetworkView configuration, not a transport backend.
use super::super::{on, props};
use crate::{
    managed::Value as Field,
    native::{
        Shared, host, lock,
        world::{Kind, legacy_views::GROUP},
    },
};
use crysirror_dotnet::clr::{Runtime, Value};

const TYPE: &str = "UnityEngine.NetworkView";
const STATE: &str = "m_StateSynchronization";
const OBSERVED: &str = "m_Observed";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for (get, set, path, default) in [
        ("get_group", "set_group", GROUP, 0),
        (
            "get_stateSynchronization",
            "set_stateSynchronization",
            STATE,
            1,
        ),
    ] {
        on(vm, e, TYPE, &[get], 0, false, move |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let value = props::with_fields(e, id, |f, _| match props::field(f, path) {
                Some(Field::Int(n)) => *n as i32,
                _ => default,
            })?;
            Ok(Some(Value::I32(value)))
        });
        on(vm, e, TYPE, &[set], 1, false, move |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let value = a[1].as_i32()?;
            if path == GROUP && !(0..32).contains(&value) {
                // Retail 4FD360 reports this without changing the group.
                let mut log = lock(&e.log, "legacy NetworkView group diagnostics")?;
                if log.len() < 10_000 {
                    log.push("Groups must be between 0 and 31.".into());
                }
                return Ok(None);
            }
            props::update_fields(e, id, |f| {
                props::set_field(f, path, Field::Int(value.into()))
            })?;
            Ok(None)
        });
    }

    on(vm, e, TYPE, &["get_observed"], 0, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let fresh = props::with_fields(e, id, |f, file| {
            file.is_none() && props::field(f, OBSERVED).is_none()
        })?;
        let value = if fresh {
            // A freshly added NetworkView observes its own Transform.
            let w = e.world()?;
            let Kind::Component(c) = &w.obj(id)?.kind else {
                return Err(host("NetworkView is not a component"));
            };
            w.wrapper(w.transform_of(c.go)?)?
        } else {
            props::get_object(e, vm, id, OBSERVED)?
        };
        Ok(Some(value))
    });
    on(vm, e, TYPE, &["set_observed"], 1, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        // A PPtr preserves identity without keeping a destroyed target alive.
        props::set_object(e, id, OBSERVED, &a[1])?;
        Ok(None)
    });
}

#[cfg(test)]
#[test]
#[ignore = "Requires retail UNITY_MODULES_2017 and UNITY_LEGACY_NETWORK_VIEW output"]
fn ec2017_legacy_network_view_properties_match_retail() -> anyhow::Result<()> {
    use super::super::core;
    use crate::native::{bind, lifecycle, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf};

    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let reference = fs::read_to_string(
        env::var_os("UNITY_LEGACY_NETWORK_VIEW").context("UNITY_LEGACY_NETWORK_VIEW")?,
    )?
    .replace("\r\n", "\n");
    let mut vm = Runtime::with_game_config(Default::default());
    let module = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let physics = vm.load_assembly(&fs::read(dir.join("UnityEngine.PhysicsModule.dll"))?)?;
    let e = session::empty_engine(super::VERSION, [640, 480]);
    bind::install(&mut vm, &e);
    let view_type = vm.find_type(module, TYPE)?;
    let body_type = vm.find_type(physics, "UnityEngine.Rigidbody")?;
    let go = core::create_game_object(&e, &mut vm, None, "view-a", false)?;
    let other = core::create_game_object(&e, &mut vm, None, "view-b", false)?;
    let gt = core::create_game_object(&e, &mut vm, None, "view-body", false)?;
    let a = core::add_component(&e, &mut vm, go, &view_type)?;
    let b = core::add_component(&e, &mut vm, other, &view_type)?;
    let rb = core::add_component(&e, &mut vm, gt, &body_type)?;
    let r = core::add_component(&e, &mut vm, gt, &view_type)?;
    let extra = core::add_component(&e, &mut vm, go, &view_type)?;
    let (a, b, at, bt, rb, r, rt, extra) = {
        let w = e.world()?;
        (
            w.wrapper(a)?,
            w.wrapper(b)?,
            w.wrapper(w.transform_of(go)?)?,
            w.wrapper(w.transform_of(other)?)?,
            w.wrapper(rb)?,
            w.wrapper(r)?,
            w.wrapper(w.transform_of(gt)?)?,
            w.wrapper(extra)?,
        )
    };
    let prop = |vm: &mut Runtime,
                name: &str,
                object: &Value,
                value: Option<Value>|
     -> anyhow::Result<Option<Value>> {
        let method = vm.find_method(module, TYPE, name, usize::from(value.is_some()))?;
        let args = if let Some(v) = value {
            vec![object.clone(), v]
        } else {
            vec![object.clone()]
        };
        Ok(vm.invoke(method, &args)?)
    };
    let get = |vm: &mut Runtime, name: &str, object: &Value| -> anyhow::Result<Value> {
        prop(vm, name, object, None)?.context("expected query return value")
    };
    let set = |vm: &mut Runtime, name: &str, object: &Value, v: Value| -> anyhow::Result<()> {
        assert!(prop(vm, name, object, Some(v))?.is_none());
        Ok(())
    };
    let num = |vm: &mut Runtime, name: &str, obj: &Value| -> anyhow::Result<i32> {
        Ok(get(vm, name, obj)?.as_i32()?)
    };
    let obs = |vm: &mut Runtime, obj: &Value| get(vm, "get_observed", obj);
    let tf = |x: bool| if x { "True" } else { "False" };
    let same = |p: &Value, q: &Value| p.as_object().ok() == q.as_object().ok();
    let typ = |vm: &mut Runtime, p: &Value| -> anyhow::Result<String> {
        let ty = vm.runtime_type(p)?;
        let name = vm.type_name(&ty)?;
        Ok(name.rsplit('.').next().unwrap_or(&name).into())
    };
    let mut rows = Vec::new();
    rows.push(format!(
        "default {} {} {} {}",
        num(&mut vm, "get_group", &a)?,
        num(&mut vm, "get_stateSynchronization", &a)?,
        tf(obs(&mut vm, &a)?.is_null()),
        tf(obs(&mut vm, &b)?.is_null())
    ));
    let a_obs = obs(&mut vm, &a)?;
    let b_obs = obs(&mut vm, &b)?;
    rows.push(format!(
        "default_type {} {} {}",
        typ(&mut vm, &a_obs)?,
        typ(&mut vm, &b_obs)?,
        tf(same(&a_obs, &at))
    ));
    let r_obs = obs(&mut vm, &r)?;
    assert!(same(&r_obs, &rt));
    rows.push(format!(
        "rigid_default {} {}",
        typ(&mut vm, &r_obs)?,
        tf(same(&r_obs, &rb))
    ));
    let extra_obs = obs(&mut vm, &extra)?;
    rows.push(format!(
        "repeat {} {} {}",
        tf(!extra.is_null()),
        tf(same(&extra, &a)),
        typ(&mut vm, &extra_obs)?
    ));
    for v in [0, 2, 31, -1, 32, 100, i32::MIN, 0] {
        set(&mut vm, "set_group", &a, Value::I32(v))?;
        rows.push(format!(
            "group {v} {} {}",
            num(&mut vm, "get_group", &a)?,
            num(&mut vm, "get_group", &b)?
        ));
    }
    for v in [0, 1, 2, 3, 31, -1, i32::MAX, i32::MIN] {
        set(&mut vm, "set_stateSynchronization", &a, Value::I32(v))?;
        rows.push(format!(
            "state {v} {} {}",
            num(&mut vm, "get_stateSynchronization", &a)?,
            num(&mut vm, "get_stateSynchronization", &b)?
        ));
    }
    set(&mut vm, "set_observed", &a, at.clone())?;
    set(&mut vm, "set_observed", &b, a.clone())?;
    rows.push(format!(
        "observe {} {}",
        tf(same(&obs(&mut vm, &a)?, &at)),
        tf(same(&obs(&mut vm, &b)?, &a))
    ));
    set(&mut vm, "set_observed", &a, bt.clone())?;
    rows.push(format!(
        "observe remote {}",
        tf(same(&obs(&mut vm, &a)?, &bt))
    ));
    lifecycle::destroy_now(&e, &mut vm, other)?;
    rows.push(format!("destroy {}", tf(obs(&mut vm, &a)?.is_null())));
    set(&mut vm, "set_observed", &a, Value::Null)?;
    rows.push(format!("clear {}", tf(obs(&mut vm, &a)?.is_null())));
    assert_eq!(
        reference.lines().next(),
        Some("unity=2017.4.24f1 peerType=Disconnected")
    );
    assert_eq!(rows, reference.lines().skip(1).collect::<Vec<_>>());
    assert_eq!(
        e.log
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.ends_with("Groups must be between 0 and 31."))
            .count(),
        4
    );
    Ok(())
}
