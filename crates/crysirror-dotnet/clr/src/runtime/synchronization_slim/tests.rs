use super::*;

fn method(
    runtime: &mut Runtime,
    owner: &str,
    name: &str,
    params: Vec<TypeSig>,
    returned: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: runtime.builtin_type(owner),
        name: name.into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: returned,
            calling_convention: 0,
            sentinel: None,
        },
        assembly: 0,
        method_args: vec![],
        method_token: None,
    }
}
fn construct(runtime: &mut Runtime, owner: &str) -> ObjectRef {
    let one = owner.ends_with("CountdownEvent") || owner.ends_with("Barrier");
    let ctor = method(
        runtime,
        owner,
        ".ctor",
        if one { vec![TypeSig::I4] } else { vec![] },
        TypeSig::Void,
    );
    let object = runtime.new_object(&ctor.owner).unwrap();
    let mut args = vec![Value::Object(object)];
    if one {
        args.push(Value::I32(1));
    }
    runtime
        .synchronization_slim_call(&ctor, &args)
        .unwrap()
        .unwrap();
    object
}
fn call(
    runtime: &mut Runtime,
    object: ObjectRef,
    name: &str,
    params: Vec<TypeSig>,
    returned: TypeSig,
    values: Vec<Value>,
) -> VmResult<Option<Value>> {
    let ty = runtime.value_type(&Value::Object(object)).unwrap();
    let owner = runtime.base_type_name(&ty).unwrap();
    let method = method(runtime, &owner, name, params, returned);
    let mut args = vec![Value::Object(object)];
    args.extend(values);
    runtime.synchronization_slim_call(&method, &args).unwrap()
}
#[test]
fn synchronization_signatures_fail_before_state_changes() {
    for (owner, name, params, returned, values) in [
        (
            "System.Threading.ManualResetEventSlim",
            "Set",
            vec![],
            TypeSig::Void,
            vec![],
        ),
        (
            "System.Threading.CountdownEvent",
            "Signal",
            vec![],
            TypeSig::Bool,
            vec![],
        ),
        (
            "System.Threading.ReaderWriterLockSlim",
            "EnterReadLock",
            vec![],
            TypeSig::Void,
            vec![],
        ),
        (
            "System.Threading.Barrier",
            "AddParticipants",
            vec![TypeSig::I4],
            TypeSig::I8,
            vec![Value::I32(1)],
        ),
    ] {
        let mut runtime = Runtime::new();
        let object = construct(&mut runtime, owner);
        let valid = method(&mut runtime, owner, name, params, returned);
        let stats = runtime.heap.stats();
        let count = runtime.sync_get(object, COUNT).unwrap();
        for index in 0..10 {
            let mut invalid = valid.clone();
            let mut args = vec![Value::Object(object)];
            args.extend(values.clone());
            match index {
                0 => invalid.signature.return_type = TypeSig::String,
                1 => invalid.signature.has_this = false,
                2 => invalid.signature.explicit_this = true,
                3 => invalid.signature.generic_arity = 1,
                4 => invalid.signature.calling_convention = 5,
                5 => invalid.signature.sentinel = Some(0),
                6 => invalid.owner.generic_args.push(TypeHandle::builtin(8)),
                7 => args.push(Value::I32(7)),
                8 => invalid.owner = runtime.builtin_type("System.IDisposable"),
                9 => invalid.method_args.push(TypeHandle::builtin(8)),
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    runtime.synchronization_slim_call(&invalid, &args),
                    Some(Err(Trap::Error(Error::Unsupported(_))))
                ),
                "{invalid:?}"
            );
            assert_eq!(runtime.sync_get(object, COUNT).unwrap(), count);
            assert_eq!(runtime.sync_i32(object, DISPOSED).unwrap(), 0);
            assert_eq!(runtime.heap.stats(), stats);
        }
    }
}
#[test]
fn pending_event_queues_are_traced_and_completion_releases_nodes() {
    let mut runtime = Runtime::new();
    let object = construct(&mut runtime, "System.Threading.ManualResetEventSlim");
    let root = runtime.heap.root(object).unwrap();
    let mut waiters = Vec::new();
    for _ in 0..128 {
        waiters.push(
            runtime
                .sync_new_waiter(object, EVENT_WAIT, &Value::Null)
                .unwrap(),
        );
    }
    assert!(!runtime.has_thread_work());
    runtime.collect_garbage().unwrap();
    assert!(waiters.iter().all(|w| runtime.heap.is_live(*w)));
    call(&mut runtime, object, "Set", vec![], TypeSig::Void, vec![]).unwrap();
    for waiter in &waiters {
        assert_eq!(runtime.sync_i32(*waiter, STATUS).unwrap(), SUCCEEDED);
        for key in [OWNER, NEXT, TOKEN] {
            assert_eq!(runtime.sync_get(*waiter, key).unwrap(), Value::Null);
        }
    }
    runtime.collect_garbage().unwrap();
    assert!(waiters.iter().all(|w| !runtime.heap.is_live(*w)));
    assert!(runtime.heap.is_live(object));
    drop(root);
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(object));
}
#[test]
fn unreachable_wait_cycles_have_no_hidden_global_roots() {
    let mut runtime = Runtime::new();
    let object = construct(&mut runtime, "System.Threading.ManualResetEventSlim");
    let waiter = runtime
        .sync_new_waiter(object, EVENT_WAIT, &Value::Null)
        .unwrap();
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(object) && !runtime.heap.is_live(waiter));
}
#[test]
fn lifecycle_rejection_preserves_pending_event_and_countdown() {
    for owner in [
        "System.Threading.ManualResetEventSlim",
        "System.Threading.CountdownEvent",
    ] {
        let mut runtime = Runtime::new();
        let object = construct(&mut runtime, owner);
        let waiter = runtime
            .sync_new_waiter(object, EVENT_WAIT, &Value::Null)
            .unwrap();
        for operation in ["Reset", "Dispose"] {
            assert!(matches!(
                call(
                    &mut runtime,
                    object,
                    operation,
                    vec![],
                    TypeSig::Void,
                    vec![]
                ),
                Err(Trap::Error(Error::Unsupported(_)))
            ));
            assert_eq!(runtime.sync_i32(object, DISPOSED).unwrap(), 0);
            assert_eq!(runtime.sync_i32(waiter, STATUS).unwrap(), PENDING);
        }
        let countdown = owner.ends_with("CountdownEvent");
        call(
            &mut runtime,
            object,
            if countdown { "Signal" } else { "Set" },
            vec![],
            if countdown {
                TypeSig::Bool
            } else {
                TypeSig::Void
            },
            vec![],
        )
        .unwrap();
        assert_eq!(runtime.sync_i32(waiter, STATUS).unwrap(), SUCCEEDED);
        call(
            &mut runtime,
            object,
            "Dispose",
            vec![],
            TypeSig::Void,
            vec![],
        )
        .unwrap();
        assert_eq!(runtime.sync_i32(object, DISPOSED).unwrap(), 1);
    }
}
#[test]
fn reader_writer_releases_empty_thread_records() {
    let mut runtime = Runtime::new();
    let object = construct(&mut runtime, "System.Threading.ReaderWriterLockSlim");
    let _root = runtime.heap.root(object).unwrap();
    call(
        &mut runtime,
        object,
        "EnterReadLock",
        vec![],
        TypeSig::Void,
        vec![],
    )
    .unwrap();
    let owner = runtime
        .sync_get(object, 0xf970_0021)
        .unwrap()
        .as_object()
        .unwrap();
    runtime.collect_garbage().unwrap();
    assert!(runtime.heap.is_live(owner));
    call(
        &mut runtime,
        object,
        "ExitReadLock",
        vec![],
        TypeSig::Void,
        vec![],
    )
    .unwrap();
    assert_eq!(runtime.sync_get(object, 0xf970_0021).unwrap(), Value::Null);
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(owner));
}
#[test]
fn barrier_phase_completion_detaches_waiters_and_late_cancel_is_inert() {
    let mut runtime = Runtime::new();
    let object = construct(&mut runtime, "System.Threading.Barrier");
    let _root = runtime.heap.root(object).unwrap();
    call(
        &mut runtime,
        object,
        "AddParticipant",
        vec![],
        TypeSig::I8,
        vec![],
    )
    .unwrap();
    let waiter = runtime
        .sync_new_waiter(object, BARRIER_WAIT, &Value::Null)
        .unwrap();
    runtime.sync_set(object, COUNT, Value::I32(1)).unwrap();
    assert_eq!(
        call(
            &mut runtime,
            object,
            "SignalAndWait",
            vec![TypeSig::I4],
            TypeSig::Bool,
            vec![Value::I32(0)]
        )
        .unwrap(),
        Some(Value::I32(1))
    );
    runtime.sync_primitive_cancel(waiter).unwrap();
    assert_eq!(runtime.sync_i32(waiter, STATUS).unwrap(), SUCCEEDED);
    assert_eq!(runtime.sync_get(waiter, OWNER).unwrap(), Value::Null);
    assert_eq!(runtime.sync_get(object, HEAD).unwrap(), Value::Null);
    runtime.collect_garbage().unwrap();
    assert!(!runtime.heap.is_live(waiter));
}
