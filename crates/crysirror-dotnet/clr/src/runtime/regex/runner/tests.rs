use super::*;
fn load(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!(
        "../../../../tests/fixtures/RegexRunnerDev20Fixture.dll"
    ))
    .unwrap()
}
fn derived(vm: &mut Runtime, assembly: usize) -> Value {
    let name = "RegexRunnerDev20Fixtures.Cases+Derived";
    let ty = vm.find_type(assembly, name).unwrap();
    let value = Value::Object(vm.new_object(&ty).unwrap());
    let method = vm.find_method(assembly, name, ".ctor", 3).unwrap();
    vm.invoke(
        method,
        &[value.clone(), Value::I32(0), Value::I32(0), Value::I32(0)],
    )
    .unwrap();
    value
}
#[test]
fn regex_runner_dev20_protected_fields_reject_forged_shapes_without_publication() {
    for name in [
        "pattern",
        "roptions",
        "factory",
        "runtextpos",
        "runtrack",
        "runmatch",
        "capsize",
        "capslist",
    ] {
        let mut vm = Runtime::new();
        let a = load(&mut vm);
        let reference = vm
            .assembly(a)
            .unwrap()
            .member_refs
            .iter()
            .find(|f| f.name == name && matches!(f.signature, MemberRefSig::Field(_)))
            .unwrap()
            .clone();
        Arc::make_mut(&mut vm.assemblies[a]).member_refs
            [(reference.token as usize & 0xff_ffff) - 1]
            .signature = MemberRefSig::Field(TypeSig::Object);
        let heap = vm.heap.stats();
        let statics = vm.statics.clone();
        assert!(
            matches!(
                vm.resolve_field(a, reference.token, &[], &[]),
                Err(Error::MissingField(_))
            ),
            "{name}"
        );
        assert_eq!(vm.heap.stats(), heap, "{name}");
        assert_eq!(vm.statics, statics, "{name}");
    }
}
#[test]
fn regex_runner_dev20_cached_runner_drops_unexposed_input() {
    for input_text in ["no marker here", "a#b"] {
        let mut vm = Runtime::new();
        let a = load(&mut vm);
        let regex = derived(&mut vm, a);
        let _root = vm.root(regex.as_object().unwrap()).unwrap();
        let input = vm.string(input_text).unwrap();
        let owner = vm.builtin_type(REGEX);
        let method = ExternalMethod {
            owner,
            name: "IsMatch".into(),
            assembly: usize::MAX,
            method_args: vec![],
            method_token: None,
            signature: MethodSig {
                has_this: true,
                explicit_this: false,
                generic_arity: 0,
                params: vec![TypeSig::String],
                return_type: TypeSig::Bool,
                calling_convention: 0,
                sentinel: None,
            },
        };
        super::super::call(&mut vm, &method, &[regex.clone(), Value::Object(input)])
            .unwrap()
            .unwrap();
        vm.transient_roots.clear();
        vm.collect_garbage().unwrap();
        assert!(
            !vm.heap.is_live(input),
            "cached runner retains input {input_text:?}"
        );
        let runner = get(&vm, &regex, runner_metadata::RUNNER_CACHE).unwrap();
        assert!(vm.heap.is_live(runner.as_object().unwrap()));
    }
}
#[test]
fn regex_runner_dev20_stack_growth_budget_preserves_existing_storage() {
    let mut vm = Runtime::new();
    let receiver = object(&mut vm, RUNNER, &[]).unwrap();
    ctor(&mut vm, &receiver).unwrap();
    let stack = int_array(&mut vm, 4).unwrap();
    write_at(&mut vm, &stack, 2, Value::I32(77)).unwrap();
    set(&mut vm, &receiver, STACK, stack.clone()).unwrap();
    set(&mut vm, &receiver, STACK_POS, Value::I32(2)).unwrap();
    let mut limits = vm.resource_limits();
    limits.heap.max_array_elements = Some(4);
    vm.set_resource_limits(limits).unwrap();
    assert!(double(&mut vm, &receiver, STACK, STACK_POS).is_err());
    assert_eq!(get(&vm, &receiver, STACK).unwrap(), stack);
    assert_eq!(number(&vm, &receiver, STACK_POS).unwrap(), 2);
    assert_eq!(int_at(&vm, &stack, 2).unwrap(), 77);
}
#[test]
fn regex_runner_dev20_character_class_subtractions_are_iterative_and_metered() {
    let mut encoded = vec![];
    for _ in 0..10001 {
        encoded.extend([0, 2, 0, 97, 98]);
    }
    let mut vm = Runtime::new();
    assert!(runner_classes::contains(&mut vm, 97, &encoded).unwrap());
    let mut limited = Runtime::with_config(RuntimeConfig {
        max_steps: Some(100),
        ..RuntimeConfig::default()
    });
    assert!(matches!(
        runner_classes::contains(&mut limited, 97, &encoded),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(limited.steps, 101);
}
#[test]
fn regex_runner_dev20_search_values_rejects_forged_binding_before_input() {
    let mut vm = Runtime::new();
    let a = vm
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/SpanSearchDev20Fixture.dll"
        ))
        .unwrap();
    let tokens = vm
        .assembly(a)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == "Create")
        .map(|m| m.token)
        .collect::<Vec<_>>();
    let original = tokens
        .into_iter()
        .find_map(|t| match vm.resolve_method(a, t, &[], &[]).unwrap() {
            CallTarget::External(e)
                if vm.base_type_name(&e.owner).unwrap() == "System.Buffers.SearchValues" =>
            {
                Some(e)
            }
            _ => None,
        })
        .unwrap();
    for variant in 0..5 {
        let mut bad = original.clone();
        match variant {
            0 => bad.signature.return_type = TypeSig::Object,
            1 => bad.signature.has_this = true,
            2 => bad.signature.explicit_this = true,
            3 => bad.signature.sentinel = Some(0),
            _ => bad.signature.params[0] = TypeSig::Object,
        }
        let heap = vm.heap.stats();
        assert!(matches!(
            vm.modern_call(&bad, &[Value::Null]),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.stats(), heap);
    }
}
