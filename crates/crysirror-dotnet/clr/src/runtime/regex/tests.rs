use super::*;

#[test]
fn platform_regex_timeout_field_rejects_forged_metadata_without_publishing() {
    let image = include_bytes!("../../../tests/fixtures/RegexDev19Fixture.dll");
    let mut probe = Runtime::new();
    let assembly = probe.load_assembly(image).unwrap();
    let reference = probe
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .find(|r| r.name == "InfiniteMatchTimeout")
        .unwrap()
        .clone();
    let MemberRefSig::Field(TypeSig::ValueType(token)) = reference.signature else {
        panic!("expected value-type field")
    };
    for signature in [TypeSig::I8, TypeSig::Class(token), TypeSig::Object] {
        let mut vm = Runtime::new();
        let assembly = vm.load_assembly(image).unwrap();
        Arc::make_mut(&mut vm.assemblies[assembly]).member_refs
            [(reference.token as usize & 0xff_ffff) - 1]
            .signature = MemberRefSig::Field(signature);
        let statics = vm.statics.clone();
        let heap = vm.heap.stats();
        assert!(matches!(
            vm.resolve_field(assembly, reference.token, &[], &[]),
            Err(Error::MissingField(_))
        ));
        assert_eq!(vm.statics, statics);
        assert_eq!(vm.heap.stats(), heap);
    }
}
fn declaration(
    owner: TypeHandle,
    name: &str,
    parameters: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner,
        assembly: usize::MAX,
        name: name.into(),
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: parameters,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
    }
}
#[test]
fn platform_regex_declared_overloads_are_checked_before_lazy_work() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(REGEX);
    let receiver = Value::Object(vm.new_object(&ty).unwrap());
    let method = declaration(ty, "Count", vec![TypeSig::String, TypeSig::I4], TypeSig::I4);
    assert!(matches!(
        call(&mut vm, &method, &[receiver, Value::Null, Value::I32(-1)]).unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    let value = collection(&mut vm, MATCHES, MATCH, vec![], Value::Null).unwrap();
    let ty = vm.builtin_type(MATCHES);
    let method = declaration(ty, "GetEnumerator", vec![], TypeSig::String);
    let before = vm.steps;
    let roots = vm.transient_roots.len();
    assert!(matches!(
        call(&mut vm, &method, &[value.clone()]).unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert_eq!(number(&vm, &value, STATE).unwrap(), 0);
    assert_eq!(vm.steps, before);
    assert_eq!(vm.transient_roots.len(), roots);
}
#[test]
fn platform_regex_program_cache_is_bounded_disableable_and_domain_local() {
    let mut vm = Runtime::new();
    let regex = vm.builtin_type(REGEX);
    vm.statics.insert(field(&regex, CACHE), Value::I32(1));
    let a = compiled(&mut vm, &[97], 0).unwrap();
    let again = compiled(&mut vm, &[97], 0).unwrap();
    assert!(Arc::ptr_eq(&a, &again));
    compiled(&mut vm, &[98], 0).unwrap();
    let replaced = compiled(&mut vm, &[97], 0).unwrap();
    assert!(!Arc::ptr_eq(&a, &replaced));
    assert_eq!(vm.regex_cache.entries.len(), 1);
    let mut set_cache = declaration(regex, "set_CacheSize", vec![TypeSig::I4], TypeSig::Void);
    set_cache.signature.has_this = false;
    call(&mut vm, &set_cache, &[Value::I32(0)])
        .unwrap()
        .unwrap();
    let x = compiled(&mut vm, &[97], 0).unwrap();
    let y = compiled(&mut vm, &[97], 0).unwrap();
    assert!(!Arc::ptr_eq(&x, &y));
    assert!(vm.regex_cache.entries.is_empty());
    let mut other = Runtime::new();
    let z = compiled(&mut other, &[97], 0).unwrap();
    assert!(!Arc::ptr_eq(&x, &z));
    assert_eq!(other.regex_cache.entries.len(), 1);
}
#[test]
fn platform_regex_class_subtraction_uses_explicit_parse_match_and_drop_stacks() {
    let pattern = "[a-".repeat(600) + "[a]" + &"]".repeat(600);
    let program = engine::parse(&pattern.encode_utf16().collect::<Vec<_>>(), 0).unwrap();
    let mut vm = Runtime::new();
    let mut budget = engine::Budget {
        vm: &mut vm,
        deadline: None,
        turkish: false,
        attempts: 0,
    };
    assert!(program.find(&[97], 0, 1, 0, &mut budget).unwrap().is_some());
    drop(program);
}
#[test]
fn platform_regex_fuel_stops_catastrophic_backtracking_without_native_recursion() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_steps: Some(1200),
        ..RuntimeConfig::default()
    });
    let program = engine::parse(&"^(a+)+$".encode_utf16().collect::<Vec<_>>(), 0).unwrap();
    let input = "aaaaaaaaaaaaaaaaaaaaaaaa!"
        .encode_utf16()
        .collect::<Vec<_>>();
    let mut budget = engine::Budget {
        vm: &mut vm,
        deadline: None,
        turkish: false,
        attempts: 0,
    };
    assert!(matches!(
        program.find(&input, 0, input.len(), 0, &mut budget),
        Err(Error::ResourceLimit(_))
    ));
    assert!(vm.steps <= 1201);
}
#[test]
fn platform_regex_pattern_nesting_and_quantifier_overflow_are_bounded() {
    let allowed = "(".repeat(300) + "a" + &")".repeat(300);
    let program = engine::parse(&allowed.encode_utf16().collect::<Vec<_>>(), 0).unwrap();
    let mut vm = Runtime::new();
    let mut budget = engine::Budget {
        vm: &mut vm,
        deadline: None,
        turkish: false,
        attempts: 0,
    };
    assert!(program.find(&[97], 0, 1, 0, &mut budget).unwrap().is_some());
    let deep = "(".repeat(1100) + "a" + &")".repeat(1100);
    assert!(matches!(
        engine::parse(&deep.encode_utf16().collect::<Vec<_>>(), 0),
        Err(Error::ResourceLimit(_))
    ));
    assert!(engine::parse(&"a{2147483648}".encode_utf16().collect::<Vec<_>>(), 0).is_err());
}
#[test]
fn platform_regex_bad_signature_does_not_initialize_the_receiver() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(REGEX);
    let receiver = Value::Object(vm.new_object(&ty).unwrap());
    let method = ExternalMethod {
        owner: ty,
        assembly: usize::MAX,
        name: ".ctor".into(),
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: vec![TypeSig::I4],
            return_type: TypeSig::Void,
            calling_convention: 0,
            sentinel: None,
        },
    };
    let roots = vm.transient_roots.len();
    assert!(call(&mut vm, &method, &[receiver.clone(), Value::I32(7)])
        .unwrap()
        .is_err());
    assert_eq!(get(&vm, &receiver, PATTERN).unwrap(), Value::Null);
    assert_eq!(vm.transient_roots.len(), roots);
}
#[test]
fn platform_regex_unicode_case_data_is_symmetric_and_contains_each_source() {
    for c in 0..=u16::MAX {
        let values = case_data::alternatives(c, false, true);
        assert!(values.contains(&c));
        for other in values {
            assert!(case_data::equivalent(other, c, false, true))
        }
    }
    assert!(case_data::equivalent(0x49, 0x131, true, false));
    assert!(!case_data::equivalent(0x49, 0x69, true, false));
    assert!(!case_data::equivalent(0x49, 0x130, false, true));
}
