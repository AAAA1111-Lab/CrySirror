use super::*;

fn method(
    owner: TypeHandle,
    name: &str,
    instance: bool,
    params: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner,
        name: name.into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: instance,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
    }
}

#[test]
fn malformed_thread_descriptors_do_not_publish_an_interrupt_or_change_pool_limits() {
    let mut runtime = Runtime::new();
    let id = runtime.thread_id;
    let object = runtime.thread_object(id, false, true).unwrap();
    let original = runtime.threading.pool_limits;
    let thread = runtime.builtin_type("System.Threading.Thread");
    let pool = runtime.builtin_type("System.Threading.ThreadPool");
    for (good, args) in [
        (
            method(thread, "Interrupt", true, vec![], TypeSig::Void),
            vec![Value::Object(object)],
        ),
        (
            method(
                pool,
                "SetMaxThreads",
                false,
                vec![TypeSig::I4, TypeSig::I4],
                TypeSig::Bool,
            ),
            vec![Value::I32(1), Value::I32(1)],
        ),
    ] {
        for variation in 0..9 {
            let mut bad = good.clone();
            match variation {
                0 => bad.signature.has_this = !bad.signature.has_this,
                1 => bad.signature.explicit_this = true,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.sentinel = Some(0),
                4 => bad.signature.generic_arity = 1,
                5 => bad.method_args.push(TypeHandle::builtin(8)),
                6 => bad.signature.return_type = TypeSig::String,
                7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                8 => bad.signature.params.push(TypeSig::I8),
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    runtime.threading_call(&bad, &args),
                    Some(Err(Trap::Error(Error::Unsupported(_))))
                ),
                "{} variation {variation}",
                good.name
            );
            assert!(!runtime.threading.threads[&id].interrupt_pending);
            let current = runtime.threading.pool_limits;
            assert_eq!(
                (
                    current.min_worker,
                    current.min_io,
                    current.max_worker,
                    current.max_io
                ),
                (
                    original.min_worker,
                    original.min_io,
                    original.max_worker,
                    original.max_io
                )
            );
        }
    }
}

#[test]
fn pending_interrupt_is_consumed_once_and_does_not_leave_wait_state_set() {
    let mut runtime = Runtime::new();
    let id = runtime.thread_id;
    runtime.thread_object(id, false, true).unwrap();
    runtime
        .threading
        .threads
        .get_mut(&id)
        .unwrap()
        .interrupt_pending = true;
    assert!(
        matches!(runtime.thread_wait_park(Some(Duration::ZERO)), Err(Error::Managed { type_name, .. }) if type_name == "System.Threading.ThreadInterruptedException")
    );
    assert_eq!(runtime.threading.threads[&id].wait_depth, 0);
    assert!(!runtime.threading.threads[&id].interrupt_pending);
    runtime.thread_wait_park(Some(Duration::ZERO)).unwrap();
    assert_eq!(runtime.threading.threads[&id].wait_depth, 0);
}

#[test]
fn pool_counter_descriptors_report_actual_queued_busy_and_completed_state() {
    let mut runtime = Runtime::new();
    let owner = runtime.builtin_type("System.Threading.ThreadPool");
    let count = method(owner.clone(), "get_ThreadCount", false, vec![], TypeSig::I4);
    let pending = method(
        owner.clone(),
        "get_PendingWorkItemCount",
        false,
        vec![],
        TypeSig::I8,
    );
    let completed = method(
        owner,
        "get_CompletedWorkItemCount",
        false,
        vec![],
        TypeSig::I8,
    );
    assert_eq!(
        runtime.thread_pool_call(&count, &[]).unwrap(),
        Some(Value::I32(0))
    );
    assert_eq!(
        runtime.thread_pool_call(&pending, &[]).unwrap(),
        Some(Value::I64(0))
    );
    assert_eq!(
        runtime.thread_pool_call(&completed, &[]).unwrap(),
        Some(Value::I64(0))
    );
    runtime.threading.pool_limits.max_worker = 1;
    runtime.queue_thread_pool(&[], |_| Ok(())).unwrap();
    assert_eq!(
        runtime.thread_pool_call(&count, &[]).unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(
        runtime.thread_pool_call(&pending, &[]).unwrap(),
        Some(Value::I64(1))
    );
    for _ in 0..1000 {
        if runtime.threading.pool_completed == 1 {
            break;
        }
        runtime.thread_park(Some(Duration::from_millis(1))).unwrap();
    }
    assert_eq!(
        runtime.thread_pool_call(&pending, &[]).unwrap(),
        Some(Value::I64(0))
    );
    assert_eq!(
        runtime.thread_pool_call(&completed, &[]).unwrap(),
        Some(Value::I64(1))
    );
    assert_eq!(runtime.threading.pool_busy, 0);
}
