use super::*;

fn constructor(runtime: &mut Runtime) -> ExternalMethod {
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/TaskLifecycleFixture.dll"
        ))
        .unwrap();
    let references = runtime.assembly(assembly).unwrap().member_refs.clone();
    for member in references {
        let Ok(CallTarget::External(method)) =
            runtime.resolve_method(assembly, member.token, &[], &[])
        else {
            continue;
        };
        if runtime.base_type_name(&method.owner).unwrap() == "System.Threading.Tasks.Task"
            && method.name == ".ctor"
            && runtime.external_key(&method).unwrap().parameter_types == ["System.Action"]
        {
            return method;
        }
    }
    panic!("independent fixture must contain Task(Action)")
}
fn start(runtime: &mut Runtime, owner: TypeHandle) -> ExternalMethod {
    let _ = runtime;
    ExternalMethod {
        owner,
        name: "Start".into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: vec![],
            return_type: TypeSig::Void,
            calling_convention: 0,
            sentinel: None,
        },
    }
}

#[test]
fn a_host_queue_budget_failure_keeps_a_created_task_retryable() {
    let mut runtime = Runtime::new();
    let constructor = constructor(&mut runtime);
    let task = runtime.new_object(&constructor.owner).unwrap();
    let _task_root = runtime.heap.root(task).unwrap();
    let action = runtime.builtin_type("System.Action");
    // A host-supplied empty invocation list is a no-op action; this is a host
    // admission-policy test, not an extra independent CLR behavior case.
    let callback = runtime
        .heap
        .allocate(ObjectData::Delegate {
            ty: action,
            invocations: vec![],
        })
        .unwrap();
    let _callback_root = runtime.heap.root(callback).unwrap();
    runtime
        .task_call(
            &constructor,
            &[Value::Object(task), Value::Object(callback)],
        )
        .unwrap();
    let mut limits = runtime.resource_limits();
    limits.max_queued_pool_work = Some(0);
    runtime.set_resource_limits(limits.clone()).unwrap();
    let method = start(&mut runtime, constructor.owner.clone());
    assert!(matches!(
        runtime.task_call(&method, &[Value::Object(task)]),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(runtime.async_status(task).unwrap(), 0);
    assert_eq!(runtime.queued_pool_resource_count(), 0);
    assert_eq!(runtime.pool_resource_worker_count(), 0);
    limits.max_queued_pool_work = None;
    runtime.set_resource_limits(limits).unwrap();
    runtime.task_call(&method, &[Value::Object(task)]).unwrap();
    runtime.run_task(task).unwrap();
    assert_eq!(runtime.async_status(task).unwrap(), SUCCEEDED);
    assert!(
        matches!(runtime.task_call(&method, &[Value::Object(task)]), Err(Trap::Error(Error::Managed { type_name, .. })) if type_name == "System.InvalidOperationException")
    );
    assert!(runtime.task_scheduler.active_tasks.is_empty());
}

#[test]
fn malformed_constructor_metadata_does_not_initialize_or_register_a_task() {
    let mut runtime = Runtime::new();
    let good = constructor(&mut runtime);
    let task = runtime.new_object(&good.owner).unwrap();
    let _root = runtime.heap.root(task).unwrap();
    let before = match runtime.heap.get(task).unwrap() {
        ObjectData::Instance { fields, .. } => fields.clone(),
        _ => unreachable!(),
    };
    for variation in 0..8 {
        let mut bad = good.clone();
        match variation {
            0 => bad.signature.has_this = false,
            1 => bad.signature.explicit_this = true,
            2 => bad.signature.calling_convention = 5,
            3 => bad.signature.generic_arity = 1,
            4 => bad.method_args.push(TypeHandle::builtin(8)),
            5 => bad.signature.return_type = TypeSig::String,
            6 => bad.signature.sentinel = Some(0),
            7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
            _ => unreachable!(),
        }
        assert!(
            matches!(
                runtime.task_call(&bad, &[Value::Object(task), Value::Null]),
                Err(Trap::Error(Error::Unsupported(_)))
            ),
            "variation {variation}"
        );
        let ObjectData::Instance { fields, .. } = runtime.heap.get(task).unwrap() else {
            unreachable!()
        };
        assert_eq!(*fields, before);
        assert_eq!(runtime.queued_pool_resource_count(), 0);
    }
}
