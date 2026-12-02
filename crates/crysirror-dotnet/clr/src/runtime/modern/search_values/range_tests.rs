use super::*;

fn method(vm: &mut Runtime, name: &str, owner: &str, arguments: &[TypeHandle]) -> ExternalMethod {
    let module = vm
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/SpanSearchDev20Fixture.dll"
        ))
        .unwrap();
    let tokens: Vec<_> = vm
        .assembly(module)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == name)
        .map(|m| m.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(mut e)) = vm.resolve_method(module, token, &[], arguments)
        else {
            continue;
        };
        if vm.base_type_name(&e.owner).unwrap() == owner {
            e.method_args = arguments.to_vec();
            if name != "Create"
                || vm.external_key(&e).unwrap().parameter_types
                    == ["System.ReadOnlySpan`1[System.Byte]"]
            {
                return e;
            }
        }
    }
    panic!("missing independent method {owner}::{name}")
}
fn input(vm: &mut Runtime, element: TypeHandle, values: Vec<Value>) -> Value {
    let array = vm.make_array(element.clone(), values).unwrap();
    let mut span = vm.builtin_type("System.ReadOnlySpan`1");
    span.generic_args = vec![element];
    vm.span_from_array(&span, Value::Object(array), 0, None)
        .unwrap()
}

#[test]
fn span_range_dev20_search_creation_restores_roots_on_allocation_failure() {
    let mut vm = Runtime::new();
    let e = method(&mut vm, "Create", FACTORY, &[]);
    let span = input(
        &mut vm,
        TypeHandle::builtin(5),
        vec![Value::I32(2), Value::I32(1)],
    );
    vm.transient_roots.push(Value::I32(91));
    let before = vm.transient_roots.clone();
    let mut limits = vm.heap.resource_limits().clone();
    limits.max_live_objects = Some(vm.heap.resource_usage().unwrap().live_objects + 1);
    vm.heap.set_resource_limits(limits).unwrap();
    let result = call(&mut vm, &e, &[span.clone()]);
    assert!(
        matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
        "{result:?}"
    );
    assert_eq!(vm.transient_roots, before);
    vm.heap
        .set_resource_limits(crate::resource_limits::HeapResourceLimits::default())
        .unwrap();
    assert!(matches!(
        call(&mut vm, &e, &[span]),
        Ok(Some(Value::Object(_)))
    ));
    assert_eq!(vm.transient_roots, before);
}

#[test]
fn span_range_dev20_sequence_compare_meters_every_equal_element() {
    let mut vm = Runtime::new();
    let element = TypeHandle::builtin(8);
    let e = method(
        &mut vm,
        "SequenceCompareTo",
        "System.MemoryExtensions",
        &[element.clone()],
    );
    let span = input(&mut vm, element, vec![Value::I32(3); 4]);
    let before = vm.steps;
    vm.config.max_steps = Some(before + 3);
    let result = call(&mut vm, &e, &[span.clone(), span]);
    assert!(
        matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
        "{result:?}"
    );
    assert_eq!(vm.steps, before + 4);
}
