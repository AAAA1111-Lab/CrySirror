//! Boundary tests supplement, rather than replace, the independent IL corpus.
use super::*;

fn load(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!("../../../tests/fixtures/NumericDev19Fixture.dll")).unwrap()
}
fn method(vm: &mut Runtime, assembly: usize, owner: &str, name: &str, parameters: &[&str]) -> ExternalMethod {
    let tokens: Vec<_> = vm.assembly(assembly).unwrap().member_refs.iter()
        .filter(|method| method.name == name).map(|method| method.token).collect();
    for token in tokens {
        let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, token, &[], &[]) else { continue; };
        if vm.base_type_name(&method.owner).unwrap() == owner
            && vm.external_key(&method).is_ok_and(|key| key.parameter_types == parameters) { return method; }
    }
    panic!("missing independent method {owner}::{name} {parameters:?}");
}
fn span(vm: &mut Runtime, array: Value, element: TypeHandle, writable: bool) -> Value {
    let mut ty = vm.builtin_type(if writable { "System.Span`1" } else { "System.ReadOnlySpan`1" });
    ty.generic_args = vec![element];
    vm.span_from_array(&ty, array, 0, None).unwrap()
}
fn address(array: ObjectRef) -> Value { Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 }) }
fn bad(result: Option<VmResult<Option<Value>>>) -> bool {
    matches!(result, Some(Err(Trap::Error(Error::InvalidProgram(_) | Error::Unsupported(_)))))
}

#[test]
fn numeric_dev19_binary_schema_and_output_validate_before_writes() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let original = method(&mut vm, assembly, "System.Buffers.Binary.BinaryPrimitives", "TryReadInt128BigEndian", &["System.ReadOnlySpan`1[System.Byte]", "System.Int128&"]);
    let input = vm.make_array(TypeHandle::builtin(5), vec![Value::I32(0x77); 16]).unwrap();
    let source = span(&mut vm, Value::Object(input), TypeHandle::builtin(5), false);
    let initial = value(&mut vm, Number { kind: Kind::Signed, bits: 123 });
    let ty = vm.builtin_type("System.Int128");
    let output = vm.make_array(ty.clone(), vec![initial.clone()]).unwrap();
    let args = [source.clone(), address(output)];
    let before = vm.heap.stats();
    for variant in 0..13 {
        let mut malformed = original.clone();
        match variant {
            0 => malformed.signature.has_this = true,
            1 => malformed.signature.explicit_this = true,
            2 => malformed.signature.calling_convention = 5,
            3 => malformed.signature.sentinel = Some(0),
            4 => malformed.signature.generic_arity = 1,
            5 => malformed.method_args.push(TypeHandle::builtin(8)),
            6 => malformed.signature.return_type = TypeSig::I4,
            7 => malformed.signature.params[1] = TypeSig::I4,
            8 => malformed.signature.params.push(TypeSig::I4),
            9 => malformed.owner.generic_args.push(TypeHandle::builtin(8)),
            10 => if let TypeSig::GenericInst { is_value_type, .. } = &mut malformed.signature.params[0] { *is_value_type = false; },
            11 => if let TypeSig::GenericInst { args, .. } = &mut malformed.signature.params[0] { args[0] = TypeSig::I4; },
            _ => malformed.signature.params[1] = TypeSig::ByRef(Box::new(TypeSig::ByRef(Box::new(TypeSig::I8)))),
        }
        assert!(bad(vm.numeric_types_call(&malformed, &args)), "signature variant {variant}");
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial.clone()]);
        assert_eq!(vm.heap.stats(), before);
    }
    let wrong_ty = vm.builtin_type("System.UInt128");
    // Matching low/high payload words cannot substitute for the declared output identity.
    let wrong_array = vm.make_array(wrong_ty.clone(), vec![initial.clone()]).unwrap();
    let wrong_box = vm.heap.allocate(ObjectData::Boxed { ty: wrong_ty, value: initial.clone() }).unwrap();
    let readonly = field(&ty, 0xfa61_7100);
    vm.statics.insert(readonly.clone(), initial.clone());
    let string = vm.string("x").unwrap();
    for output_ref in [Value::Null, Value::I32(1), address(wrong_array),
        Value::ByRef(ManagedByRef::Boxed(wrong_box)),
        Value::ByRef(ManagedByRef::Static(readonly.clone())),
        Value::ByRef(ManagedByRef::StringElement { string, index: 0 }),
        Value::ByRef(ManagedByRef::ArrayElement { array: output, index: 1 })] {
        let before = vm.heap.stats();
        assert!(bad(vm.numeric_types_call(&original, &[source.clone(), output_ref])));
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial.clone()]);
        assert_eq!(vm.read_byref(&ManagedByRef::Boxed(wrong_box)).unwrap(), initial);
        assert_eq!(vm.heap.stats(), before);
    }
    for allowance in [0, 1, 15] {
        vm.config.max_steps = Some(vm.steps + allowance);
        assert!(matches!(vm.numeric_types_call(&original, &args), Some(Err(Trap::Error(Error::ResourceLimit(_))))));
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial.clone()]);
    }
    assert_eq!(vm.read_byref(&ManagedByRef::Static(readonly)).unwrap(), initial);
    assert_eq!(vm.get_string(string).unwrap(), "x");
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn numeric_dev19_binary_overlap_validates_all_input_words_and_budget_first() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let reverse = method(&mut vm, assembly, "System.Buffers.Binary.BinaryPrimitives", "ReverseEndianness", &["System.ReadOnlySpan`1[System.Int128]", "System.Span`1[System.Int128]"]);
    let ty = vm.builtin_type("System.Int128");
    let word = value(&mut vm, Number { kind: Kind::Signed, bits: 123 });
    let input = vm.make_array(ty.clone(), vec![word.clone(), Value::I32(7)]).unwrap();
    let output = vm.make_array(ty.clone(), vec![word.clone(); 2]).unwrap();
    let source = span(&mut vm, Value::Object(input), ty.clone(), false);
    let destination = span(&mut vm, Value::Object(output), ty.clone(), true);
    assert!(bad(vm.numeric_types_call(&reverse, &[source, destination.clone()])));
    assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![word.clone(); 2]);
    let source = span(&mut vm, Value::Object(output), ty, false);
    for allowance in [0, 1, 31] {
        vm.config.max_steps = Some(vm.steps + allowance);
        assert!(matches!(vm.numeric_types_call(&reverse, &[source.clone(), destination.clone()]), Some(Err(Trap::Error(Error::ResourceLimit(_))))));
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![word.clone(); 2]);
    }
    assert!(vm.transient_roots.is_empty());
}

fn conversion(vm: &mut Runtime, assembly: usize, own: TypeHandle, other: TypeHandle, from: bool) -> ExternalMethod {
    let mut owner = vm.builtin_type("System.Numerics.INumberBase`1");
    owner.generic_args = vec![own];
    ExternalMethod { owner, name: if from { "TryConvertFromChecked" } else { "TryConvertToChecked" }.into(), assembly, method_token: None, method_args: vec![other],
        signature: MethodSig { has_this: false, explicit_this: false, generic_arity: 1, calling_convention: 0, sentinel: None, return_type: TypeSig::Bool,
            params: if from { vec![TypeSig::MVar(0), TypeSig::ByRef(Box::new(TypeSig::Var(0)))] }
                else { vec![TypeSig::Var(0), TypeSig::ByRef(Box::new(TypeSig::MVar(0)))] } } }
}

#[test]
fn numeric_dev19_conversion_schema_readonly_outputs_and_budget_are_atomic() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let ty = vm.builtin_type("System.Half");
    let original = conversion(&mut vm, assembly, ty.clone(), TypeHandle::builtin(8), true);
    let initial = value(&mut vm, Number { kind: Kind::Half, bits: 0x3555 });
    let output = vm.make_array(ty.clone(), vec![initial.clone()]).unwrap();
    let args = [Value::I32(42), address(output)];
    let before = vm.heap.stats();
    for variant in 0..12 {
        let mut malformed = original.clone();
        match variant {
            0 => malformed.signature.has_this = true,
            1 => malformed.signature.explicit_this = true,
            2 => malformed.signature.calling_convention = 5,
            3 => malformed.signature.sentinel = Some(0),
            4 => malformed.signature.generic_arity = 0,
            5 => malformed.method_args.clear(),
            6 => malformed.signature.return_type = TypeSig::I4,
            7 => malformed.signature.params[0] = TypeSig::ByRef(Box::new(TypeSig::MVar(0))),
            8 => malformed.signature.params[1] = TypeSig::Var(0),
            9 => malformed.signature.params[1] = TypeSig::ByRef(Box::new(TypeSig::ByRef(Box::new(TypeSig::Var(0))))),
            10 => malformed.owner.generic_args.push(TypeHandle::builtin(8)),
            _ => malformed.signature.params[1] = TypeSig::ByRef(Box::new(TypeSig::I4)),
        }
        assert!(bad(vm.numeric_types_call(&malformed, &args)), "conversion signature {variant}");
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial.clone()]);
        assert_eq!(vm.heap.stats(), before);
    }
    let readonly = field(&ty, 0xfa61_7101);
    vm.statics.insert(readonly.clone(), initial.clone());
    let wrong = vm.make_array(TypeHandle::builtin(8), vec![initial.clone()]).unwrap();
    let boxed = vm.heap.allocate(ObjectData::Boxed { ty: TypeHandle::builtin(8), value: initial.clone() }).unwrap();
    for output_ref in [address(wrong), Value::ByRef(ManagedByRef::Boxed(boxed)), Value::ByRef(ManagedByRef::Static(readonly.clone()))] {
        assert!(bad(vm.numeric_types_call(&original, &[Value::I32(42), output_ref])));
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial.clone()]);
    }
    vm.config.max_steps = Some(vm.steps);
    assert!(matches!(vm.numeric_types_call(&original, &args), Some(Err(Trap::Error(Error::ResourceLimit(_))))));
    assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial.clone()]);
    assert_eq!(vm.read_byref(&ManagedByRef::Static(readonly)).unwrap(), initial);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn numeric_dev19_custom_converter_body_contract_validates_before_callback() {
    for from in [true, false] {
        for variant in 0..9 {
            let mut vm = Runtime::new();
            let assembly = load(&mut vm);
            let token = vm.assembly(assembly).unwrap().types.iter().find(|ty| ty.name == "Bridge").unwrap().token;
            let bridge = TypeHandle::new(assembly, token);
            let other = if from { TypeHandle::builtin(8) } else { vm.builtin_type("System.Half") };
            let original = conversion(&mut vm, assembly, bridge.clone(), other.clone(), from);
            let selected = vm.constrained_static_target(CallTarget::External(original.clone()), &bridge).unwrap();
            let CallTarget::Managed(selected) = selected else { panic!("real MethodImpl did not select managed code") };
            let output_ty = if from { bridge.clone() } else { other };
            let initial = vm.default_value(&output_ty).unwrap();
            let output = vm.make_array(output_ty, vec![initial.clone()]).unwrap();
            let input = if from { Value::I32(17) } else { vm.default_value(&bridge).unwrap() };
            let metadata = Arc::make_mut(&mut vm.assemblies[assembly]);
            let method = metadata.methods.iter_mut().find(|method| method.token == selected.token).unwrap();
            match variant {
                0 => method.flags &= !0x10,
                1 => method.signature.has_this = true,
                2 => method.signature.explicit_this = true,
                3 => method.signature.calling_convention = 5,
                4 => method.signature.sentinel = Some(0),
                5 => method.signature.return_type = TypeSig::I4,
                6 => method.signature.params[0] = TypeSig::ByRef(Box::new(method.signature.params[0].clone())),
                7 => method.signature.params[1] = TypeSig::I4,
                _ => method.signature.params[1] = TypeSig::ByRef(Box::new(TypeSig::ByRef(Box::new(TypeSig::I4)))),
            }
            let heap = vm.heap.stats();
            let statics = vm.statics.clone();
            assert!(bad(vm.numeric_types_call(&original, &[input, address(output)])), "from={from} body variant {variant}");
            assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![initial]);
            assert_eq!(vm.statics, statics, "malformed method ran a callback");
            assert_eq!(vm.heap.stats(), heap);
            assert!(vm.transient_roots.is_empty());
        }
    }
}

#[test]
fn numeric_dev19_big_integer_conversion_rejects_noncanonical_storage() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let big = vm.builtin_type("System.Numerics.BigInteger");
    let half = vm.builtin_type("System.Half");
    let convert = conversion(&mut vm, assembly, big.clone(), half.clone(), false);
    let canonical = vm.default_value(&big).unwrap();
    let Value::Struct(record) = canonical else { panic!("BigInteger default representation") };
    let zero = value(&mut vm, Number { kind: Kind::Half, bits: 0x3555 });
    let output = vm.make_array(half.clone(), vec![zero.clone()]).unwrap();
    let mut extra = record.clone();
    extra.fields.insert(field(&big, 0xfa20_ffff), Value::I32(0));
    let wrong_box = vm.heap.allocate(ObjectData::Boxed { ty: half, value: Value::Struct(record) }).unwrap();
    for input in [Value::Struct(extra), Value::Object(wrong_box)] {
        assert!(bad(vm.numeric_types_call(&convert, &[input, address(output)])));
        assert_eq!(vm.array_elements(&Value::Object(output)).unwrap(), vec![zero.clone()]);
    }
}

#[test]
fn numeric_dev19_inventory_is_a_schema_index_and_all_binary_signatures_are_selected() {
    assert_eq!(catalog_dev19::API.len(), 1620);
    assert!(catalog_dev19::API.windows(2).all(|row| (row[0].0, row[0].1) <= (row[1].0, row[1].1)));
    let binary: Vec<_> = catalog_dev19::API.iter().filter(|row| row.0 == "System.Buffers.Binary.BinaryPrimitives").collect();
    assert_eq!(binary.len(), 126);
    assert!(binary.iter().all(|row| !row.2 && row.3 == 0 && (row.1 == "ReverseEndianness" || row.1.ends_with("BigEndian") || row.1.ends_with("LittleEndian"))));
}

#[test]
fn numeric_dev19_half_nan_operand_order_matches_independent_coreclr8() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(include_bytes!("../../../validation/dev19/numeric-reference/NanOrder.dll")).unwrap();
    let names = ["op_Addition", "op_Subtraction", "op_Multiply", "op_Division", "op_Modulus"];
    let methods: Vec<_> = names.iter().map(|name| method(&mut vm, assembly, "System.Half", name, &["System.Half", "System.Half"])).collect();
    let mut rows = 0;
    for row in include_str!("../../../validation/dev19/numeric-reference/NanOrder.txt").lines() {
        let fields: Vec<_> = row.split('|').map(|field| u16::from_str_radix(field, 16).unwrap()).collect();
        assert_eq!(fields.len(), 7);
        let left = value(&mut vm, Number { kind: Kind::Half, bits: u128::from(fields[0]) });
        let right = value(&mut vm, Number { kind: Kind::Half, bits: u128::from(fields[1]) });
        for (index, method) in methods.iter().enumerate() {
            let result = vm.numeric_types_call(method, &[left.clone(), right.clone()]).unwrap().unwrap().unwrap();
            assert_eq!(read(&vm, &result).unwrap().unwrap().bits as u16, fields[index + 2], "{} {:04x} {:04x}", names[index], fields[0], fields[1]);
        }
        rows += 1;
    }
    assert_eq!(rows, 64);
}
