//! Contract and resource boundaries beyond expressible verified C# calls.
use super::*;

fn graph_assembly(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!(
        "../../../../tests/fixtures/JsonGraphFixture.dll"
    ))
    .unwrap()
}

#[test]
fn platform_json_graph_handler_signatures_do_not_allocate_singletons() {
    let mut vm = Runtime::new();
    let module = graph_assembly(&mut vm);
    let original = reference(&mut vm, module, references::HANDLER, "get_Preserve", |_| {
        true
    });
    let before = vm.heap.stats();
    let statics = vm.statics.clone();
    for change in 0..8 {
        let mut method = original.clone();
        match change {
            0 => method.signature.has_this = true,
            1 => method.signature.explicit_this = true,
            2 => method.signature.calling_convention = 5,
            3 => method.signature.sentinel = Some(0),
            4 => method.signature.generic_arity = 1,
            5 => method.owner.generic_args.push(TypeHandle::builtin(8)),
            6 => method.signature.return_type = TypeSig::Object,
            _ => {
                let TypeSig::Class(token) = method.signature.return_type else {
                    panic!("handler must be a class");
                };
                method.signature.return_type = TypeSig::ValueType(token);
            }
        }
        assert!(
            matches!(
                invoke(&mut vm, &method, &[]),
                Err(Trap::Error(Error::Unsupported(_)))
            ),
            "variant {change}"
        );
        assert_eq!(vm.heap.stats(), before);
        assert_eq!(vm.statics, statics);
        assert!(vm.transient_roots.is_empty());
    }
    let first = invoke(&mut vm, &original, &[]).unwrap();
    let second = invoke(&mut vm, &original, &[]).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        vm.heap.stats().allocated_objects,
        before.allocated_objects + 1
    );
}

#[test]
fn platform_json_graph_date_out_refs_fail_before_value_or_write() {
    let mut vm = Runtime::new();
    let module = graph_assembly(&mut vm);
    let parse_method = parse_method(&mut vm, module);
    let document = parse(&mut vm, &parse_method, "\"2024-02-29T12:34:56Z\"");
    let _root = vm.heap.root(document.as_object().unwrap()).unwrap();
    let element = dom::element(&mut vm, document, 0);
    let method = reference(&mut vm, module, ELEMENT, "TryGetDateTime", |_| true);
    let wrong = vm
        .make_array(TypeHandle::builtin(10), vec![Value::I64(71)])
        .unwrap();
    let readonly = field(&TypeHandle::builtin(14), 0xfba0_7ff1);
    let value = vm.time_value("System.DateTime", 123, 1, 0);
    vm.statics.insert(readonly.clone(), value.clone());
    let before = vm.heap.stats();
    for output in [
        Value::Null,
        Value::ByRef(ManagedByRef::ArrayElement {
            array: wrong,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::Static(readonly.clone())),
    ] {
        assert!(matches!(
            invoke(&mut vm, &method, &[element.clone(), output]),
            Err(Trap::Error(Error::InvalidProgram(_)))
        ));
        assert_eq!(vm.heap.stats(), before);
        assert!(vm.transient_roots.is_empty());
    }
    assert_eq!(vm.statics.get(&readonly), Some(&value));
    assert_eq!(
        vm.read_byref(&ManagedByRef::ArrayElement {
            array: wrong,
            index: 0
        })
        .unwrap(),
        Value::I64(71)
    );
}

#[test]
fn platform_json_graph_parameterized_depth_uses_bounded_guest_frames() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_frames: 16,
        gc_stress: true,
        ..Default::default()
    });
    let module = graph_assembly(&mut vm);
    let ty = vm
        .find_type(module, "JsonGraphFixtures.ImmutableLink")
        .unwrap();
    let mut method = reference(&mut vm, module, SERIALIZER, "Deserialize", |signature| {
        signature.generic_arity == 1
            && signature.params.len() == 2
            && signature.params[0] == TypeSig::String
    });
    method.method_args = vec![ty.clone()];
    let text = format!("{}null{}", "{\"Next\":".repeat(1024), "}".repeat(1024));
    let text = ascii(&mut vm, &text).unwrap();
    let options_ty = vm.builtin_type(OPTIONS);
    let options = Value::Object(vm.new_object(&options_ty).unwrap());
    set(&mut vm, &options, MAX_DEPTH, Value::I32(1024)).unwrap();
    let mut value = invoke(&mut vm, &method, &[text, options]).unwrap().unwrap();
    assert!(vm.transient_roots.is_empty());
    let _root = vm.heap.root(value.as_object().unwrap()).unwrap();
    let getter = vm.find_method_by_signature(&ty, "get_Next", &[]).unwrap();
    let mut count = 0;
    while !matches!(value, Value::Null) {
        count += 1;
        value = vm
            .invoke_managed(getter.clone(), vec![value])
            .unwrap()
            .unwrap();
    }
    assert_eq!(count, 1024);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn platform_json_graph_rejected_identity_work_cleans_roots_and_recovers() {
    let mut vm = Runtime::new();
    let module = graph_assembly(&mut vm);
    let ty = vm.find_type(module, "JsonGraphFixtures.Node").unwrap();
    let value = Value::Object(vm.new_object(&ty).unwrap());
    let options_ty = vm.builtin_type(OPTIONS);
    let options = Value::Object(vm.new_object(&options_ty).unwrap());
    let preserve = reference(&mut vm, module, references::HANDLER, "get_Preserve", |_| {
        true
    });
    let preserve = invoke(&mut vm, &preserve, &[]).unwrap().unwrap();
    set(&mut vm, &options, REFERENCE_HANDLER, preserve).unwrap();
    let method = serialize_method(&mut vm, module, ty);
    let args = [value, options];
    vm.transient_roots.extend_from_slice(&args);
    let roots = vm.transient_roots.clone();
    let first = invoke(&mut vm, &method, &args).unwrap().unwrap();
    let expected = vm.string_value(&first).unwrap();
    assert!(String::from_utf16(&expected)
        .unwrap()
        .starts_with("{\"$id\":\"1\""));
    vm.config.max_steps = Some(vm.steps + 12);
    assert!(matches!(
        invoke(&mut vm, &method, &args),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.transient_roots, roots);
    vm.config.max_steps = None;
    vm.collect_garbage().unwrap();
    let recovered = invoke(&mut vm, &method, &args).unwrap().unwrap();
    assert_eq!(vm.string_value(&recovered).unwrap(), expected);
    assert_eq!(vm.transient_roots, roots);
}
