//! Host-side boundary checks that a well-formed C# fixture cannot express.
use super::*;
mod graph;

fn assembly(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!("../../../tests/fixtures/JsonFixture.dll"))
        .unwrap()
}

fn reference(
    vm: &mut Runtime,
    assembly: usize,
    owner: &str,
    name: &str,
    shape: impl Fn(&MethodSig) -> bool,
) -> ExternalMethod {
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|member| member.name == name)
        .map(|member| member.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(mut method)) = vm.resolve_method(assembly, token, &[], &[])
        else {
            continue;
        };
        if vm.base_type_name(&method.owner).unwrap() == owner && shape(&method.signature) {
            if method.signature.generic_arity == 1 {
                method.method_args = vec![TypeHandle::builtin(8)];
            }
            return method;
        }
    }
    panic!("missing genuine fixture reference {owner}::{name}")
}

fn parse_method(vm: &mut Runtime, assembly: usize) -> ExternalMethod {
    reference(vm, assembly, DOCUMENT, "Parse", |sig| {
        !sig.has_this && sig.params.len() == 2 && sig.params[0] == TypeSig::String
    })
}

fn serialize_method(vm: &mut Runtime, assembly: usize, ty: TypeHandle) -> ExternalMethod {
    let mut method = reference(vm, assembly, SERIALIZER, "Serialize", |sig| {
        sig.generic_arity == 1 && sig.params.len() == 2 && sig.return_type == TypeSig::String
    });
    method.method_args = vec![ty];
    method
}

fn simple_method(
    vm: &mut Runtime,
    owner: &str,
    name: &str,
    params: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(owner),
        name: name.into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params,
            return_type: result,
        },
    }
}

fn invoke(vm: &mut Runtime, method: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    call(vm, method, args).expect("JSON method was not routed")
}

fn parse(vm: &mut Runtime, method: &ExternalMethod, input: &str) -> Value {
    let input = ascii(vm, input).unwrap();
    let ty = vm.builtin_type(DOCUMENT_OPTIONS);
    invoke(vm, method, &[input, record(&ty, &[])])
        .unwrap()
        .unwrap()
}

#[test]
fn platform_json_malformed_signatures_are_rejected_before_side_effects() {
    let mut vm = Runtime::new();
    let module = assembly(&mut vm);
    let original = parse_method(&mut vm, module);
    let input = ascii(&mut vm, "[1]").unwrap();
    let options_ty = vm.builtin_type(DOCUMENT_OPTIONS);
    let args = [input.clone(), record(&options_ty, &[])];
    vm.transient_roots.push(input);
    let roots = vm.transient_roots.clone();
    let before = vm.heap.stats();
    for variant in 0..12 {
        let mut method = original.clone();
        match variant {
            0 => method.signature.has_this = true,
            1 => method.signature.explicit_this = true,
            2 => method.signature.calling_convention = 5,
            3 => method.signature.sentinel = Some(0),
            4 => method.signature.generic_arity = 1,
            5 => method.method_args.push(TypeHandle::builtin(8)),
            6 => method.signature.params[0] = TypeSig::ByRef(Box::new(TypeSig::String)),
            7 => {
                let TypeSig::ValueType(token) = original.signature.params[1] else {
                    panic!("options must be a value type");
                };
                method.signature.params[1] = TypeSig::Class(token);
            }
            8 => {
                let TypeSig::Class(token) = original.signature.return_type else {
                    panic!("document must be a class");
                };
                method.signature.return_type = TypeSig::ValueType(token);
            }
            9 => {
                method.signature.return_type =
                    TypeSig::ByRef(Box::new(original.signature.return_type.clone()))
            }
            10 => {
                method.signature.params[1] =
                    TypeSig::ByRef(Box::new(original.signature.params[1].clone()))
            }
            _ => method.owner.generic_args.push(TypeHandle::builtin(8)),
        }
        let result = invoke(&mut vm, &method, &args);
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "variant {variant}: {result:?}"
        );
        assert_eq!(vm.heap.stats(), before, "variant {variant} allocated");
        assert_eq!(vm.transient_roots, roots, "variant {variant} leaked roots");
    }
    let mut method = serialize_method(&mut vm, module, TypeHandle::builtin(8));
    let options_ty = vm.builtin_type(OPTIONS);
    let options = Value::Object(vm.new_object(&options_ty).unwrap());
    let before_options = vm.heap.get(options.as_object().unwrap()).unwrap().clone();
    let TypeSig::Class(token) = method.signature.params[1] else {
        panic!("serializer options must be a class");
    };
    method.signature.params[1] = TypeSig::ValueType(token);
    assert!(matches!(
        invoke(&mut vm, &method, &[Value::I32(7), options.clone()]),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert_eq!(
        vm.heap.get(options.as_object().unwrap()).unwrap(),
        &before_options,
        "invalid call froze or mutated options"
    );
    assert_eq!(vm.transient_roots, roots);

    let document = parse(&mut vm, &original, "[1]");
    let element = dom::element(&mut vm, document.clone(), 0);
    let borrowed = simple_method(
        &mut vm,
        "System.Object",
        "GetArrayLength",
        vec![],
        TypeSig::I4,
    );
    assert!(
        call(&mut vm, &borrowed, &[element]).is_none(),
        "Object borrowed an unrelated JsonElement API"
    );
    let enum_ty = vm.builtin_type(ARRAY_ENUM);
    let enumerator = record(
        &enum_ty,
        &[
            (OWNER, document),
            (INDEX, Value::I32(0)),
            (POSITION, Value::I32(-1)),
        ],
    );
    let typed_current = reference(&mut vm, module, ARRAY_ENUM, "get_Current", |sig| {
        sig.params.is_empty()
    });
    let mut nongeneric_wrong_return = typed_current.clone();
    nongeneric_wrong_return.owner = vm.builtin_type("System.Collections.IEnumerator");
    let mut generic_wrong_return = typed_current.clone();
    generic_wrong_return.owner = vm.builtin_type("System.Collections.Generic.IEnumerator`1");
    generic_wrong_return.owner.generic_args = vec![vm.builtin_type(ELEMENT)];
    generic_wrong_return.signature.return_type = TypeSig::Object;
    let list_token = vm
        .assembly(module)
        .unwrap()
        .type_refs
        .iter()
        .find(|ty| ty.namespace == "System.Collections.Generic" && ty.name == "List`1")
        .unwrap()
        .token;
    let mut wrong_get_enumerator = typed_current;
    wrong_get_enumerator.name = "GetEnumerator".into();
    wrong_get_enumerator.signature.return_type = TypeSig::GenericInst {
        is_value_type: false,
        base: list_token,
        args: vec![TypeSig::I4],
    };
    let before = vm.heap.stats();
    for method in [
        nongeneric_wrong_return,
        generic_wrong_return,
        wrong_get_enumerator,
    ] {
        let result = invoke(&mut vm, &method, std::slice::from_ref(&enumerator));
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "forged enumeration slot: {result:?}"
        );
        assert_eq!(
            vm.heap.stats(),
            before,
            "forged slot allocated a boxed enumerator/current"
        );
        assert_eq!(vm.transient_roots, roots);
    }
}

#[test]
fn platform_json_budget_failures_release_temporary_roots() {
    for heap_failure in [false, true] {
        let mut vm = Runtime::new();
        let module = assembly(&mut vm);
        let method = parse_method(&mut vm, module);
        let input = ascii(&mut vm, "[\"retained\"]").unwrap();
        vm.transient_roots.push(input.clone());
        let roots = vm.transient_roots.clone();
        let baseline = vm.heap.stats();
        let ty = vm.builtin_type(DOCUMENT_OPTIONS);
        let args = [input, record(&ty, &[])];
        if heap_failure {
            vm.heap
                .set_resource_limits(crate::HeapResourceLimits {
                    max_live_objects: Some(baseline.live_objects + 2),
                    ..Default::default()
                })
                .unwrap();
        } else {
            vm.config.max_steps = Some(vm.steps);
        }
        let result = invoke(&mut vm, &method, &args);
        assert!(
            matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
            "{result:?}"
        );
        assert_eq!(vm.transient_roots, roots);
        if heap_failure {
            assert_eq!(
                vm.heap.stats().allocated_objects,
                baseline.allocated_objects + 2,
                "must fail after partial staging"
            );
        } else {
            assert_eq!(
                vm.heap.stats(),
                baseline,
                "step preflight must not allocate"
            );
        }
        vm.collect_garbage().unwrap();
        assert_eq!(
            vm.heap.stats().live_objects,
            baseline.live_objects,
            "failed document remained rooted"
        );
        vm.config.max_steps = None;
        vm.heap.set_resource_limits(Default::default()).unwrap();
        assert!(
            invoke(&mut vm, &method, &args).unwrap().is_some(),
            "runtime did not recover after rejected admission"
        );
        assert_eq!(vm.transient_roots, roots);
    }
    let mut vm = Runtime::new();
    let module = assembly(&mut vm);
    let method = serialize_method(&mut vm, module, TypeHandle::builtin(14));
    let input = ascii(&mut vm, "<").unwrap();
    let _root = vm.heap.root(input.as_object().unwrap()).unwrap();
    vm.heap
        .set_resource_limits(crate::HeapResourceLimits {
            max_string_code_units: Some(2),
            ..Default::default()
        })
        .unwrap();
    let baseline = vm.heap.stats();
    assert!(matches!(
        invoke(&mut vm, &method, &[input, Value::Null]),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert!(vm.transient_roots.is_empty());
    assert_eq!(
        vm.heap.stats(),
        baseline,
        "failed escaping allocated a managed output"
    );
}

#[test]
fn platform_json_invalid_out_refs_precede_base64_allocation() {
    let mut vm = Runtime::new();
    let module = assembly(&mut vm);
    let parse = parse_method(&mut vm, module);
    let document = self::parse(&mut vm, &parse, "\"AQID\"");
    let _document_root = vm.heap.root(document.as_object().unwrap()).unwrap();
    let element = dom::element(&mut vm, document.clone(), 0);
    let method = simple_method(
        &mut vm,
        ELEMENT,
        "TryGetBytesFromBase64",
        vec![TypeSig::ByRef(Box::new(TypeSig::SzArray(Box::new(
            TypeSig::U1,
        ))))],
        TypeSig::Bool,
    );
    let array = vm
        .make_array(TypeHandle::builtin(28), vec![Value::Null])
        .unwrap();
    let text = vm.string("x").unwrap();
    let readonly = field(&TypeHandle::builtin(14), 0xfba0_7ff0);
    vm.statics.insert(readonly.clone(), Value::Null);
    let invalid = [
        Value::Null,
        Value::ByRef(ManagedByRef::Local {
            frame: u64::MAX,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::ArrayElement { array, index: 3 }),
        Value::ByRef(ManagedByRef::StringElement {
            string: text,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::Static(readonly.clone())),
    ];
    let before = vm.heap.stats();
    vm.heap
        .set_resource_limits(crate::HeapResourceLimits {
            max_live_objects: Some(before.live_objects),
            ..Default::default()
        })
        .unwrap();
    for output in invalid {
        let result = invoke(&mut vm, &method, &[element.clone(), output]);
        assert!(
            matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
            "malformed output did not precede allocation: {result:?}"
        );
        assert_eq!(vm.heap.stats(), before);
        assert!(vm.transient_roots.is_empty());
    }
    assert_eq!(vm.statics.get(&readonly), Some(&Value::Null));
    assert_eq!(
        vm.read_byref(&ManagedByRef::ArrayElement { array, index: 0 })
            .unwrap(),
        Value::Null
    );
}

#[test]
fn platform_json_elements_and_clones_have_traced_independent_owners() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..Default::default()
    });
    let module = assembly(&mut vm);
    let parse = parse_method(&mut vm, module);
    let document = self::parse(&mut vm, &parse, "\"survives\"");
    let weak_document = vm.heap.downgrade(document.as_object().unwrap()).unwrap();
    let element = dom::element(&mut vm, document.clone(), 0);
    let node = dom::node(&vm, &element).unwrap().2;
    let text = get(&vm, &node, TEXT).unwrap();
    let weak_text = vm.heap.downgrade(text.as_object().unwrap()).unwrap();
    let element_ty = vm.builtin_type(ELEMENT);
    let boxed = vm
        .box_for_type(element.clone(), &element_ty)
        .unwrap()
        .as_object()
        .unwrap();
    let element_root = vm.heap.root(boxed).unwrap();
    vm.collect_garbage().unwrap();
    assert!(weak_document.upgrade(&vm.heap).unwrap().is_some());
    assert!(weak_text.upgrade(&vm.heap).unwrap().is_some());
    let clone = reference(&mut vm, module, ELEMENT, "Clone", |sig| {
        sig.params.is_empty()
    });
    let cloned = invoke(&mut vm, &clone, std::slice::from_ref(&element))
        .unwrap()
        .unwrap();
    let cloned_owner = get(&vm, &cloned, OWNER).unwrap();
    assert_ne!(cloned_owner, document);
    let cloned_box = vm
        .box_for_type(cloned.clone(), &element_ty)
        .unwrap()
        .as_object()
        .unwrap();
    let clone_root = vm.heap.root(cloned_box).unwrap();
    let dispose = simple_method(&mut vm, DOCUMENT, "Dispose", vec![], TypeSig::Void);
    invoke(&mut vm, &dispose, std::slice::from_ref(&document)).unwrap();
    vm.collect_garbage().unwrap();
    assert!(
        weak_text.upgrade(&vm.heap).unwrap().is_none(),
        "disposed document retained its payload"
    );
    assert_eq!(
        dom::display(&vm, &cloned).unwrap(),
        "survives".encode_utf16().collect::<Vec<_>>()
    );
    assert!(
        matches!(dom::node(&vm, &element), Err(Error::Managed { type_name, .. }) if type_name == "System.ObjectDisposedException")
    );
    drop(element_root);
    vm.collect_garbage().unwrap();
    assert!(weak_document.upgrade(&vm.heap).unwrap().is_none());
    drop(clone_root);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 0);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn platform_json_deep_values_use_iterative_work_stacks() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_frames: 16,
        gc_stress: true,
        ..Default::default()
    });
    let module = assembly(&mut vm);
    let mut value = Value::Null;
    for _ in 0..2048 {
        value = Value::Object(vm.make_array(TypeHandle::builtin(28), vec![value]).unwrap());
    }
    let graph_root = vm.heap.root(value.as_object().unwrap()).unwrap();
    let graph_type = vm.value_type(&value).unwrap();
    let options_ty = vm.builtin_type(OPTIONS);
    let options = Value::Object(vm.new_object(&options_ty).unwrap());
    set(&mut vm, &options, MAX_DEPTH, Value::I32(2048)).unwrap();
    let options_root = vm.heap.root(options.as_object().unwrap()).unwrap();
    vm.collect_garbage().unwrap();
    let encode = serialize_method(&mut vm, module, graph_type);
    let encoded = invoke(&mut vm, &encode, &[value, options.clone()])
        .unwrap()
        .unwrap();
    let expected = format!("{}null{}", "[".repeat(2048), "]".repeat(2048));
    assert_eq!(
        vm.string_value(&encoded).unwrap(),
        expected.encode_utf16().collect::<Vec<_>>()
    );
    assert!(vm.transient_roots.is_empty());
    let encoded_root = vm.heap.root(encoded.as_object().unwrap()).unwrap();
    let mut decode = reference(&mut vm, module, SERIALIZER, "Deserialize", |sig| {
        sig.generic_arity == 1 && sig.params.len() == 2 && sig.params[0] == TypeSig::String
    });
    let element_ty = vm.builtin_type(ELEMENT);
    decode.method_args = vec![element_ty.clone()];
    let element = invoke(&mut vm, &decode, &[encoded, options.clone()])
        .unwrap()
        .unwrap();
    let encode = serialize_method(&mut vm, module, element_ty);
    let encoded_again = invoke(&mut vm, &encode, &[element, options])
        .unwrap()
        .unwrap();
    assert_eq!(
        vm.string_value(&encoded_again).unwrap(),
        expected.encode_utf16().collect::<Vec<_>>()
    );
    assert!(vm.transient_roots.is_empty());
    drop((graph_root, options_root, encoded_root));
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 0);
}
