use super::*;

fn default_method(vm: &mut Runtime, equal: bool) -> ExternalMethod {
    let mut owner = vm.builtin_type(if equal { EQUAL } else { ORDER });
    owner.generic_args = vec![TypeHandle::builtin(8)];
    ExternalMethod {
        signature: MethodSig {
            has_this: false,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params: vec![],
            return_type: TypeSig::GenericInst {
                is_value_type: false,
                base: owner.token,
                args: vec![TypeSig::Var(0)],
            },
        },
        owner,
        name: "get_Default".into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
    }
}

#[test]
fn default_factory_rejects_malformed_descriptors_before_cache_creation() {
    for equal in [false, true] {
        let mut vm = Runtime::new();
        let good = default_method(&mut vm, equal);
        for mode in 0..7 {
            let mut bad = good.clone();
            match mode {
                0 => bad.signature.return_type = TypeSig::Object,
                1 => bad.signature.explicit_this = true,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.sentinel = Some(0),
                4 => bad.signature.generic_arity = 1,
                5 => bad.method_args.push(TypeHandle::builtin(8)),
                _ => bad.owner.generic_args.clear(),
            }
            let before = vm.heap.stats();
            let statics = vm.statics.len();
            assert!(matches!(
                vm.comparers_call(&bad, &[]),
                Some(Err(Trap::Error(Error::Unsupported(_))))
            ));
            assert_eq!(vm.heap.stats().allocated_objects, before.allocated_objects);
            assert_eq!(vm.statics.len(), statics);
        }
        let first = vm.comparers_call(&good, &[]).unwrap().unwrap().unwrap();
        vm.collect_garbage().unwrap();
        assert_eq!(vm.comparers_call(&good, &[]).unwrap().unwrap(), Some(first));
    }
}

#[test]
fn explicit_interface_rejects_incompatible_closed_return_and_argument_types() {
    let mut vm = Runtime::new();
    let factory = default_method(&mut vm, false);
    let receiver = vm.comparers_call(&factory, &[]).unwrap().unwrap().unwrap();
    let mut owner = vm.builtin_type("System.Collections.Generic.IComparer`1");
    owner.generic_args = vec![TypeHandle::builtin(8)];
    let good = ExternalMethod {
        owner,
        name: "Compare".into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params: vec![TypeSig::Var(0), TypeSig::Var(0)],
            return_type: TypeSig::I4,
        },
    };
    let args = [receiver, Value::I32(2), Value::I32(1)];
    assert_eq!(
        vm.comparers_call(&good, &args).unwrap().unwrap(),
        Some(Value::I32(1))
    );
    for mode in 0..5 {
        let mut bad = good.clone();
        match mode {
            0 => bad.signature.params[1] = TypeSig::I8,
            1 => bad.signature.return_type = TypeSig::Bool,
            2 => bad.owner.generic_args[0] = TypeHandle::builtin(10),
            3 => bad.signature.explicit_this = true,
            _ => bad.signature.sentinel = Some(0),
        }
        assert!(matches!(
            vm.comparers_call(&bad, &args),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
    }
}

#[test]
fn nongeneric_static_field_validation_precedes_culture_capture() {
    let mut vm = Runtime::new();
    let owner = vm.builtin_type(NONGENERIC);
    let before = vm.heap.stats().allocated_objects;
    assert!(matches!(
        resolve_intrinsic_field(
            &mut vm,
            &owner,
            "Default",
            usize::MAX,
            &TypeSig::Object,
            &[]
        ),
        Err(Error::MissingField(_))
    ));
    assert_eq!(vm.heap.stats().allocated_objects, before);
    let good = resolve_intrinsic_field(
        &mut vm,
        &owner,
        "Default",
        usize::MAX,
        &TypeSig::Class(owner.token),
        &[],
    )
    .unwrap()
    .unwrap();
    let value = vm.read_static_field(&good).unwrap();
    vm.collect_garbage().unwrap();
    assert_eq!(vm.read_static_field(&good).unwrap(), value);
}
