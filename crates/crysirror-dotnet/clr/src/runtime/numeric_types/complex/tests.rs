//! Host boundaries complement the separately compiled CoreCLR oracle.
use super::*;
fn load(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!(
        "../../../../tests/fixtures/ComplexDev20Fixture.dll"
    ))
    .unwrap()
}
fn method(vm: &mut Runtime, a: usize, name: &str, p: &[&str]) -> ExternalMethod {
    let tokens: Vec<_> = vm
        .assembly(a)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == name)
        .map(|m| m.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(e)) = vm.resolve_method(a, token, &[], &[]) else {
            continue;
        };
        if vm.base_type_name(&e.owner).unwrap() == NAME
            && vm
                .external_key(&e)
                .is_ok_and(|key| key.parameter_types == p)
        {
            return e;
        }
    }
    panic!("missing independent Complex method {name} {p:?}")
}
fn address(array: ObjectRef) -> Value {
    Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 })
}
fn bad(r: Option<VmResult<Option<Value>>>) -> bool {
    matches!(
        r,
        Some(Err(Trap::Error(
            Error::Unsupported(_) | Error::InvalidProgram(_)
        )))
    )
}
fn span(vm: &mut Runtime, array: Value, element: u32, writable: bool) -> Value {
    let mut ty = vm.builtin_type(if writable {
        "System.Span`1"
    } else {
        "System.ReadOnlySpan`1"
    });
    ty.generic_args = vec![TypeHandle::builtin(element)];
    vm.span_from_array(&ty, array, 0, None).unwrap()
}
#[test]
fn complex_dev20_exact_signature_and_storage_identity() {
    let mut vm = Runtime::new();
    let a = load(&mut vm);
    let e = method(
        &mut vm,
        a,
        "TryParse",
        &[
            "System.String",
            "System.Globalization.NumberStyles",
            "System.IFormatProvider",
            "System.Numerics.Complex&",
        ],
    );
    let ty = vm.builtin_type(NAME);
    let initial = value(&mut vm, C::new(9.0, -2.0));
    let out = vm.make_array(ty.clone(), vec![initial.clone()]).unwrap();
    let text = vm.string("<1; 2>").unwrap();
    let args = [
        Value::Object(text),
        Value::I32(0xe7),
        Value::Null,
        address(out),
    ];
    let before = vm.heap.stats();
    for variant in 0..12 {
        let mut e = e.clone();
        match variant {
            0 => e.signature.has_this = true,
            1 => e.signature.explicit_this = true,
            2 => e.signature.calling_convention = 5,
            3 => e.signature.sentinel = Some(1),
            4 => e.signature.generic_arity = 1,
            5 => e.method_args.push(ty.clone()),
            6 => e.owner.generic_args.push(ty.clone()),
            7 => e.signature.return_type = TypeSig::I4,
            8 => e.signature.params[0] = TypeSig::Object,
            9 => e.signature.params[3] = TypeSig::I4,
            10 => e.signature.params.push(TypeSig::I4),
            _ => {
                if let TypeSig::ByRef(inner) = &mut e.signature.params[3] {
                    if let TypeSig::ValueType(token) = inner.as_ref() {
                        *inner = Box::new(TypeSig::Class(*token));
                    }
                }
            }
        };
        assert!(bad(vm.numeric_types_call(&e, &args)), "signature {variant}");
        assert_eq!(
            vm.array_elements(&Value::Object(out)).unwrap(),
            vec![initial.clone()]
        );
        assert_eq!(vm.heap.stats(), before);
    }
    let Value::Struct(s) = initial.clone() else {
        unreachable!()
    };
    let mut wrong = s.clone();
    wrong.fields.insert(field(&ty, REAL), Value::I64(9));
    let mut extra = s.clone();
    extra.fields.insert(field(&ty, REAL + 17), Value::F64(1.0));
    let mut generic = s.clone();
    generic.ty.generic_args.push(TypeHandle::builtin(8));
    for malformed in [
        Value::Struct(wrong),
        Value::Struct(extra),
        Value::Struct(generic),
    ] {
        let arr = vm.make_array(ty.clone(), vec![malformed.clone()]).unwrap();
        let mut args = args.clone();
        args[3] = address(arr);
        assert!(bad(vm.numeric_types_call(&e, &args)));
        assert_eq!(
            vm.array_elements(&Value::Object(arr)).unwrap(),
            vec![malformed]
        );
    }
}
#[test]
fn complex_dev20_outputs_readonly_and_budget_fail_before_writes() {
    let mut vm = Runtime::new();
    let a = load(&mut vm);
    let e = method(
        &mut vm,
        a,
        "TryFormat",
        &[
            "System.Span`1[System.Char]",
            "System.Int32&",
            "System.ReadOnlySpan`1[System.Char]",
            "System.IFormatProvider",
        ],
    );
    let n = value(&mut vm, C::new(1234.0, -5678.0));
    let output = vm
        .make_array(TypeHandle::builtin(3), vec![Value::I32(95); 12])
        .unwrap();
    let dest = span(&mut vm, Value::Object(output), 3, true);
    let counts = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(91)])
        .unwrap();
    let format = span(&mut vm, Value::Null, 3, false);
    let args = [n, dest, address(counts), format, Value::Null];
    let wrong_arr = vm
        .make_array(TypeHandle::builtin(9), vec![Value::I32(91)])
        .unwrap();
    let wrong_box = vm
        .heap
        .allocate(ObjectData::Boxed {
            ty: TypeHandle::builtin(9),
            value: Value::I32(91),
        })
        .unwrap();
    let static_count = field(&TypeHandle::builtin(8), 0xfa64_8000);
    vm.statics.insert(static_count.clone(), Value::I32(91));
    let string = vm.string("x").unwrap();
    for count in [
        Value::Null,
        address(wrong_arr),
        Value::ByRef(ManagedByRef::Boxed(wrong_box)),
        Value::ByRef(ManagedByRef::Static(static_count)),
        Value::ByRef(ManagedByRef::StringElement { string, index: 0 }),
    ] {
        let mut args = args.clone();
        args[2] = count;
        assert!(bad(vm.numeric_types_call(&e, &args)));
        assert_eq!(
            vm.array_elements(&Value::Object(output)).unwrap(),
            vec![Value::I32(95); 12]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(counts)).unwrap(),
            vec![Value::I32(91)]
        );
    }
    for budget in [0, 7, 8, 16] {
        vm.config.max_steps = Some(vm.steps + budget);
        assert!(matches!(
            vm.numeric_types_call(&e, &args),
            Some(Err(Trap::Error(Error::ResourceLimit(_))))
        ));
        assert_eq!(
            vm.array_elements(&Value::Object(output)).unwrap(),
            vec![Value::I32(95); 12]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(counts)).unwrap(),
            vec![Value::I32(91)]
        );
    }
    vm.config.max_steps = None;
    assert!(matches!(
        vm.numeric_types_call(&e, &args),
        Some(Ok(Some(Value::I32(0))))
    ));
    // A short valid buffer is allowed to retain the CLR's partial formatting writes.
    assert_ne!(
        vm.array_elements(&Value::Object(output)).unwrap(),
        vec![Value::I32(95); 12]
    );
    assert_eq!(
        vm.array_elements(&Value::Object(counts)).unwrap(),
        vec![Value::I32(0)]
    );
}
#[test]
fn complex_dev20_field_schema_and_managed_size_are_independent_of_layout() {
    let mut vm = Runtime::new();
    let a = load(&mut vm);
    let e = method(
        &mut vm,
        a,
        "Parse",
        &["System.String", "System.IFormatProvider"],
    );
    let ty = vm.builtin_type(NAME);
    let TypeSig::ValueType(token) = e.signature.return_type else {
        panic!("reference marker")
    };
    let before = vm.statics.len();
    assert!(matches!(
        vm.numeric_complex_field(&ty, "One", a, &TypeSig::Class(token), &[]),
        Err(Error::MissingField(_))
    ));
    assert_eq!(vm.statics.len(), before);
    assert!(matches!(
        vm.numeric_complex_field(&ty, "One", a, &TypeSig::R8, &[]),
        Err(Error::MissingField(_))
    ));
    assert_eq!(vm.statics.len(), before);
    let field = vm
        .numeric_complex_field(&ty, "One", a, &TypeSig::ValueType(token), &[])
        .unwrap()
        .unwrap();
    let one = vm.read_byref(&ManagedByRef::Static(field.clone())).unwrap();
    assert!(operand(&vm, &one).unwrap().eq(C::ONE));
    assert_eq!(super::super::simd_size(&vm, &ty).unwrap(), Some(16));
    let mut fake = ty;
    fake.generic_args.push(TypeHandle::builtin(8));
    assert_eq!(super::super::simd_size(&vm, &fake).unwrap(), None);
    assert!(output(&mut vm, &Value::ByRef(ManagedByRef::Static(field))).is_err());
}
