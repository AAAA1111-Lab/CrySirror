use crysirror_dotnet::clr as unity_clr;
use std::sync::{Arc, Mutex};
use unity_clr::heap::ObjectData;
use unity_clr::runtime::{MethodKey, RuntimeConfig};
use unity_clr::unity::{
    serialized_fields, FrameScheduler, ManagedCallback, ObjectIdentityTable, TestHost,
};
use unity_clr::{Runtime, TypeHandle, Value};

fn load_fixture(runtime: &mut Runtime) -> usize {
    runtime
        .load_assembly(include_bytes!("fixtures/Fixture.dll.bytes"))
        .unwrap()
}

fn load_unity_fixtures(runtime: &mut Runtime) -> usize {
    runtime
        .load_assembly(include_bytes!("fixtures/UnityEngine.TestShim.dll.bytes"))
        .unwrap();
    runtime
        .load_assembly(include_bytes!("fixtures/UnityScript.dll.bytes"))
        .unwrap()
}

#[test]
fn unity_serialization_policy_selects_instance_fields_only() {
    let fixture = unity_clr::Assembly::parse(include_bytes!("fixtures/Fixture.dll.bytes")).unwrap();
    let base = fixture
        .types
        .iter()
        .find(|ty| ty.namespace == "Fixtures" && ty.name == "Base")
        .unwrap();
    let base_names = serialized_fields(&fixture, base.token)
        .unwrap()
        .into_iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    assert!(base_names.contains(&"X"));

    let generic_state = fixture
        .types
        .iter()
        .find(|ty| ty.namespace == "Fixtures" && ty.name == "GenericState`1")
        .unwrap();
    assert!(serialized_fields(&fixture, generic_state.token)
        .unwrap()
        .is_empty());

    let shim =
        unity_clr::Assembly::parse(include_bytes!("fixtures/UnityEngine.TestShim.dll.bytes")).unwrap();
    let object = shim
        .types
        .iter()
        .find(|ty| ty.namespace == "UnityEngine" && ty.name == "Object")
        .unwrap();
    let object_names = serialized_fields(&shim, object.token)
        .unwrap()
        .into_iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    assert!(!object_names.contains(&"NativeId"));

    let script = unity_clr::Assembly::parse(include_bytes!("fixtures/UnityScript.dll.bytes")).unwrap();
    let mover = script
        .types
        .iter()
        .find(|ty| ty.namespace == "Fixtures" && ty.name == "Mover")
        .unwrap();
    let mover_names = serialized_fields(&script, mover.token)
        .unwrap()
        .into_iter()
        .map(|field| field.name.as_str())
        .collect::<Vec<_>>();
    assert!(mover_names.contains(&"Speed"));
}

#[test]
fn unity_shaped_script_uses_real_managed_calls_and_host_bindings() {
    let mut runtime = Runtime::new();
    let script = load_unity_fixtures(&mut runtime);
    let host = TestHost::install(&mut runtime);
    let result = runtime
        .invoke_static(script, "Fixtures.UnityCases", "RunProbe", &[])
        .unwrap();
    assert_eq!(result, Some(Value::I32(12325))); // Independently verified by Mono + C embedding host.
    let state = host.snapshot().unwrap();
    assert_eq!(state.events, [1, 2, 2, 3, 4]);
    assert_eq!(state.positions.get(&1), Some(&[3.0, 0.5, 0.0]));
}

#[test]
fn host_can_collect_during_internal_calls() {
    let mut runtime = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let script = load_unity_fixtures(&mut runtime);
    let host = TestHost::install_with_gc(&mut runtime, true);
    assert_eq!(
        runtime
            .invoke_static(script, "Fixtures.UnityCases", "RunProbe", &[])
            .unwrap(),
        Some(Value::I32(12325))
    );
    assert_eq!(host.snapshot().unwrap().positions[&1], [3.0, 0.5, 0.0]);
}

#[test]
fn managed_only_unity_shaped_value_types_match_mono() {
    let mut runtime = Runtime::new();
    let script = load_unity_fixtures(&mut runtime);
    assert_eq!(
        runtime
            .invoke_static(script, "Fixtures.UnityCases", "RunManagedOnly", &[])
            .unwrap(),
        Some(Value::I32(579))
    );
}

#[test]
fn native_identity_roots_wrapper_and_reuse_never_revives_old_identity() {
    let mut runtime = Runtime::new();
    let mut identities = ObjectIdentityTable::new();
    let a = runtime.new_object(&TypeHandle::builtin(28)).unwrap();
    let old = identities.register(&runtime, 55, a).unwrap();
    runtime.collect_garbage().unwrap();
    assert!(runtime.heap.is_live(a));
    assert_eq!(identities.wrapper(old), Some(a));
    assert!(identities.destroy(old));
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(a));
    let b = runtime.new_object(&TypeHandle::builtin(28)).unwrap();
    let new = identities.register(&runtime, 55, b).unwrap();
    assert_ne!(old.generation, new.generation);
    assert!(!identities.is_alive(old));
    assert!(identities.is_alive(new));
    assert!(!identities.destroy(old));
    assert_eq!(identities.identity(b), Some(new));
    identities.clear();
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(b));
}

#[test]
fn rooted_instance_callback_survives_collection_and_releases_on_drop() {
    let mut runtime = Runtime::new();
    let a = load_fixture(&mut runtime);
    let ty = runtime.find_type(a, "Fixtures.Base").unwrap();
    let instance = runtime.new_object(&ty).unwrap();
    runtime.set_field(instance, "X", Value::I32(5)).unwrap();
    let method = runtime
        .find_method(a, "Fixtures.Base", "Compute", 1)
        .unwrap();
    let callback =
        ManagedCallback::new(&runtime, method, Some(instance), vec![Value::I32(7)]).unwrap();
    runtime.collect_garbage().unwrap();
    assert_eq!(callback.invoke(&mut runtime).unwrap(), Some(Value::I32(12)));
    let mut other_runtime = Runtime::new();
    assert!(callback.invoke(&mut other_runtime).is_err());
    drop(callback);
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(instance));
}

#[test]
fn frame_callbacks_are_ordered_repeatable_and_cancellable() {
    let mut runtime = Runtime::new();
    let a = load_fixture(&mut runtime);
    let method = runtime
        .find_method(a, "Fixtures.Cases", "ArithmeticArgs", 2)
        .unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let captured = events.clone();
    runtime.bind(
        MethodKey::new(
            "Fixtures.Cases",
            "ArithmeticArgs",
            &["System.Int32", "System.Int32"],
            true,
        ),
        move |_, values| {
            captured.lock().unwrap().push(values[0].as_i32()?);
            Ok(Some(Value::I32(0)))
        },
    );
    let callback = |runtime: &Runtime, n| {
        ManagedCallback::new(
            runtime,
            method.clone(),
            None,
            vec![Value::I32(n), Value::I32(0)],
        )
        .unwrap()
    };
    let mut scheduler = FrameScheduler::new();
    scheduler.after(1, callback(&runtime, 1)).unwrap();
    let repeated = scheduler.every(2, callback(&runtime, 2)).unwrap();
    scheduler.after(2, callback(&runtime, 3)).unwrap();
    assert_eq!(scheduler.tick(&mut runtime).unwrap().invoked, 1);
    assert_eq!(scheduler.tick(&mut runtime).unwrap().invoked, 2);
    assert_eq!(*events.lock().unwrap(), [1, 2, 3]);
    assert!(scheduler.cancel(repeated));
    assert_eq!(scheduler.tick(&mut runtime).unwrap().invoked, 0);
    assert_eq!(scheduler.tick(&mut runtime).unwrap().invoked, 0);
    assert!(scheduler.is_empty());
}

#[test]
fn iterator_is_rooted_across_frames_and_finishes() {
    let mut runtime = Runtime::new();
    let script = load_unity_fixtures(&mut runtime);
    let host = TestHost::install_with_gc(&mut runtime, true);
    let enumerator = runtime
        .invoke_static(script, "Fixtures.UnityCases", "CreateCoroutine", &[])
        .unwrap()
        .unwrap()
        .as_object()
        .unwrap();
    let ty = match runtime.heap.get(enumerator).unwrap() {
        ObjectData::Instance { ty, .. } => ty.clone(),
        _ => panic!("expected iterator instance"),
    };
    let type_name = runtime.type_name(&ty).unwrap();
    let method = runtime
        .find_method(script, &type_name, "MoveNext", 0)
        .unwrap();
    let callback = ManagedCallback::new(&runtime, method, Some(enumerator), vec![]).unwrap();
    let mut scheduler = FrameScheduler::new();
    scheduler.coroutine(callback).unwrap();
    runtime.collect_garbage().unwrap();
    assert!(scheduler.tick(&mut runtime).unwrap().failures.is_empty());
    assert!(host.snapshot().unwrap().events.is_empty());
    runtime.collect_garbage().unwrap();
    assert!(scheduler.tick(&mut runtime).unwrap().failures.is_empty());
    assert_eq!(host.snapshot().unwrap().events, [3]);
    runtime.collect_garbage().unwrap();
    let final_tick = scheduler.tick(&mut runtime).unwrap();
    assert!(final_tick.failures.is_empty());
    assert_eq!(final_tick.completed, 1);
    assert_eq!(host.snapshot().unwrap().events, [3, 4]);
    assert!(scheduler.is_empty());
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(enumerator));
}

#[test]
fn game_domain_executes_pure_il_and_explicitly_bound_methods() {
    let mut runtime = Runtime::with_game_config(RuntimeConfig::default());
    let fixture = load_fixture(&mut runtime);
    for (method, value) in [
        ("InstanceField", 13), ("MathAbs", 37), ("ArraySum", 26),
        ("GenericList", 53), ("Dictionary", 28), ("ReflectionName", 5),
        ("CapturedLambda", 17), ("EventCallback", 12),
    ] {
        assert_eq!(
            runtime.invoke_static(fixture, "Fixtures.Cases", method, &[]).unwrap(),
            Some(Value::I32(value))
        );
    }
    let script = load_unity_fixtures(&mut runtime);
    let host = TestHost::install(&mut runtime);
    assert_eq!(
        runtime.invoke_static(script, "Fixtures.UnityCases", "RunProbe", &[]).unwrap(),
        Some(Value::I32(12325))
    );
    assert_eq!(host.snapshot().unwrap().events, [1, 2, 2, 3, 4]);
}
