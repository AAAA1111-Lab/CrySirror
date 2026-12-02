use super::*;

fn methods(vm: &mut Runtime) -> (ExternalMethod, ExternalMethod) {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/TaskFactoryFixture.dll"
        ))
        .unwrap();
    let members = vm.assembly(assembly).unwrap().member_refs.clone();
    let mut ctor = None;
    let mut start = None;
    for member in members {
        let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, member.token, &[], &[])
        else {
            continue;
        };
        if vm.base_type_name(&method.owner).unwrap() != "System.Threading.Tasks.TaskFactory" {
            continue;
        }
        if method.signature.generic_arity != 0 {
            continue;
        }
        let key = vm.external_key(&method).unwrap();
        if method.name == ".ctor" && key.parameter_types.is_empty() {
            ctor = Some(method.clone());
        }
        if method.name == "StartNew"
            && key.parameter_types == ["System.Action", "System.Threading.CancellationToken"]
        {
            start = Some(method);
        }
    }
    (ctor.unwrap(), start.unwrap())
}

#[test]
fn platform_factory_signatures_reject_without_side_effects() {
    let mut vm = Runtime::new();
    let (ctor, start) = methods(&mut vm);
    let object = vm.new_object(&ctor.owner).unwrap();
    let _root = vm.heap.root(object).unwrap();
    let token = vm.async_token_value(&Value::Null).unwrap();
    for good in [ctor, start] {
        let arguments = if good.name == ".ctor" {
            vec![Value::Object(object)]
        } else {
            vec![Value::Object(object), Value::Null, token.clone()]
        };
        for variation in 0..9 {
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
                8 => bad.signature.params.push(TypeSig::I4),
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    vm.task_call(&bad, &arguments),
                    Err(Trap::Error(Error::Unsupported(_)))
                ),
                "{} variation {variation}",
                good.name
            );
            let ObjectData::Instance { fields, .. } = vm.heap.get(object).unwrap() else {
                unreachable!()
            };
            assert!(fields.is_empty());
            assert_eq!(vm.queued_pool_resource_count(), 0);
            assert_eq!(vm.pool_resource_worker_count(), 0);
        }
    }
}

#[test]
fn platform_factory_scheduler_admission_preserves_roots() {
    let native = crate::platform::supports_native_threads();
    let mut vm = Runtime::new();
    let (ctor, start) = methods(&mut vm);
    let factory = vm.new_object(&ctor.owner).unwrap();
    let _factory = vm.heap.root(factory).unwrap();
    vm.task_call(&ctor, &[Value::Object(factory)]).unwrap();
    vm.lifecycle_default_scheduler().unwrap();
    vm.capture_execution_context().unwrap();
    let ty = vm.builtin_type("System.Action");
    let callback = vm
        .heap
        .allocate(ObjectData::Delegate {
            ty,
            invocations: vec![],
        })
        .unwrap();
    let _callback = vm.heap.root(callback).unwrap();
    let source_ty = vm.builtin_type("System.Threading.CancellationTokenSource");
    let source = vm.new_object(&source_ty).unwrap();
    let _source = vm.heap.root(source).unwrap();
    let token_ty = vm.builtin_type("System.Threading.CancellationToken");
    let token = vm.async_struct(token_ty.clone(), &[(SOURCE, Value::Object(source))]);
    let arguments = [Value::Object(factory), Value::Object(callback), token];
    vm.collect_garbage().unwrap();
    let before = vm.heap.stats();
    let mut limits = vm.resource_limits();
    if native {
        limits.max_queued_pool_work = Some(0);
        vm.set_resource_limits(limits.clone()).unwrap();
    }
    let outcome = vm.task_call(&start, &arguments);
    if native {
        assert!(matches!(outcome, Err(Trap::Error(Error::ResourceLimit(_)))));
    } else {
        assert!(matches!(outcome, Err(Trap::Error(Error::Unsupported(_)))));
    }
    assert!(vm
        .async_list(&Value::Object(source), CALLBACKS)
        .unwrap()
        .is_empty());
    assert_eq!(vm.queued_pool_resource_count(), 0);
    assert_eq!(vm.pool_resource_worker_count(), 0);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, before.live_objects);
    assert_eq!(
        vm.heap.stats().root_registrations,
        before.root_registrations
    );
    // An already canceled operation requires no worker, including under a zero
    // queue budget and on a target with no native thread implementation.
    let canceled = vm.async_struct(token_ty, &[(CANCELED, Value::I32(1))]);
    let task = vm
        .task_call(
            &start,
            &[Value::Object(factory), Value::Object(callback), canceled],
        )
        .unwrap()
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(vm.async_status(task).unwrap(), CANCELLED);
    assert_eq!(vm.queued_pool_resource_count(), 0);
    assert_eq!(vm.pool_resource_worker_count(), 0);
    assert!(vm.task_scheduler.active_tasks.is_empty());
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, before.live_objects);
    assert_eq!(
        vm.heap.stats().root_registrations,
        before.root_registrations
    );
    if native {
        limits.max_queued_pool_work = None;
        vm.set_resource_limits(limits).unwrap();
        let task = vm
            .task_call(&start, &arguments)
            .unwrap()
            .unwrap()
            .as_object()
            .unwrap();
        vm.run_task(task).unwrap();
        assert_eq!(vm.async_status(task).unwrap(), SUCCEEDED);
    }
}
