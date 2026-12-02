use super::*;
use crate::resource_limits::HeapResourceLimits;
fn method(vm: &mut Runtime, family: &str, name: &str) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(family), name: name.into(), assembly: usize::MAX,
        method_args: vec![], method_token: None,
        signature: MethodSig { has_this: true, explicit_this: false,
            calling_convention: 0, generic_arity: 0, sentinel: None,
            params: vec![], return_type: TypeSig::Void },
    }
}
fn create(vm: &mut Runtime, family: &str) -> Value {
    let receiver = new(vm, family, &[]).unwrap();
    let key = bytes(vm, &[3; 32]).unwrap();
    let ctor = method(vm, family, ".ctor");
    call(vm, &ctor, &[receiver.clone(), key], &[BYTE_ARRAY.into()], VOID, family).unwrap();
    receiver
}
fn as_span(vm: &mut Runtime, value: Value, writable: bool) -> Value {
    let mut ty = vm.builtin_type(if writable { "System.Span`1" } else { "System.ReadOnlySpan`1" });
    ty.generic_args.push(TypeHandle::builtin(5));
    vm.span_from_array(&ty, value, 0, None).unwrap()
}
#[test]
fn aead_budget_refusal_keeps_both_destinations_and_key_unchanged() {
    for family in [GCM, CCM, CHACHA] {
        for spans in [false, true] {
            for encrypt in [false, true] {
                let mut vm = Runtime::new();
                let receiver = create(&mut vm, family);
                let nonce = bytes(&mut vm, &[7; 12]).unwrap();
                let input = bytes(&mut vm, &[9; 4097]).unwrap();
                let output = bytes(&mut vm, &[0x55; 4097]).unwrap();
                let tag = bytes(&mut vm, &[0x66; 16]).unwrap();
                let aad = bytes(&mut vm, &[1; 4097]).unwrap();
                let mut values = if encrypt {
                    vec![receiver.clone(), nonce, input, output.clone(), tag.clone(), aad]
                } else { vec![receiver.clone(), nonce, input, tag.clone(), output.clone(), aad] };
                let parameters: Vec<String> = if spans {
                    for (i, value) in values.iter_mut().enumerate().skip(1) {
                        *value = as_span(&mut vm, value.clone(), i == 4 || encrypt && i == 3);
                    }
                    if encrypt { [READ_SPAN, READ_SPAN, SPAN, SPAN, READ_SPAN].map(str::to_owned).to_vec() }
                    else { [READ_SPAN, READ_SPAN, READ_SPAN, SPAN, READ_SPAN].map(str::to_owned).to_vec() }
                } else { vec![BYTE_ARRAY.to_owned(); 5] };
                let e = method(&mut vm, family, if encrypt { "Encrypt" } else { "Decrypt" });
                vm.config.max_steps = Some(vm.steps + 100);
                let before = vm.heap.resource_usage().unwrap();
                let result = call(&mut vm, &e, &values, &parameters, VOID, family);
                assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))), "{family} spans={spans}: {result:?}");
                assert_eq!(vm.io_bytes(&output).unwrap(), [0x55; 4097]);
                assert_eq!(vm.io_bytes(&tag).unwrap(), [0x66; 16]);
                assert_eq!(vm.io_bytes(&get(&vm, &receiver, A_KEY).unwrap()).unwrap(), [3; 32]);
                assert_eq!(before, vm.heap.resource_usage().unwrap());
            }
        }
    }
}

#[test]
fn aead_key_allocation_refusal_keeps_constructor_uninitialized() {
    for family in [GCM, CCM, CHACHA] {
        let mut vm = Runtime::new();
        let receiver = new(&mut vm, family, &[]).unwrap();
        let key = bytes(&mut vm, &[3; 32]).unwrap();
        let ctor = method(&mut vm, family, ".ctor");
        let live = vm.heap.resource_usage().unwrap().live_objects;
        vm.heap.set_resource_limits(HeapResourceLimits { max_live_objects: Some(live), ..Default::default() }).unwrap();
        let result = call(&mut vm, &ctor, &[receiver.clone(), key], &[BYTE_ARRAY.into()], VOID, family);
        assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))), "{result:?}");
        for token in [A_KEY, A_TAG, A_DISPOSED] { assert!(matches!(get(&vm, &receiver, token).unwrap(), Value::Null)); }
    }
}

#[test]
fn aead_dispose_clears_retained_managed_key_and_is_idempotent() {
    for family in [GCM, CCM, CHACHA] {
        let mut vm = Runtime::new();
        let receiver = create(&mut vm, family);
        let key = get(&vm, &receiver, A_KEY).unwrap();
        let dispose = method(&mut vm, family, "Dispose");
        call(&mut vm, &dispose, &[receiver.clone()], &[], VOID, family).unwrap();
        call(&mut vm, &dispose, &[receiver.clone()], &[], VOID, family).unwrap();
        assert_eq!(vm.io_bytes(&key).unwrap(), [0; 32]);
        assert!(matches!(get(&vm, &receiver, A_KEY).unwrap(), Value::Null));
        assert_eq!(number(&vm, &receiver, A_DISPOSED).unwrap(), 1);
    }
}

#[test]
fn aead_authentication_failure_clears_only_the_selected_slice() {
    for family in [GCM, CCM, CHACHA] {
        let mut vm = Runtime::new();
        let receiver = create(&mut vm, family);
        let n = bytes(&mut vm, &[7; 12]).unwrap();
        let c = bytes(&mut vm, &[8; 257]).unwrap();
        let t = bytes(&mut vm, &[9; 16]).unwrap();
        let out = bytes(&mut vm, &[0x55; 273]).unwrap();
        let mut ty = vm.builtin_type("System.Span`1"); ty.generic_args.push(TypeHandle::builtin(5));
        let destination = vm.span_from_array(&ty, out.clone(), 7, Some(257)).unwrap();
        let empty = bytes(&mut vm, &[]).unwrap();
        let values = vec![receiver, as_span(&mut vm, n, false), as_span(&mut vm, c, false),
            as_span(&mut vm, t, false), destination, as_span(&mut vm, empty, false)];
        let e = method(&mut vm, family, "Decrypt");
        let result = call(&mut vm, &e, &values, &[READ_SPAN.into(), READ_SPAN.into(), READ_SPAN.into(), SPAN.into(), READ_SPAN.into()], VOID, family);
        assert!(result.is_err());
        let output = vm.io_bytes(&out).unwrap();
        assert_eq!(&output[..7], &[0x55; 7]);
        assert_eq!(&output[7..264], &[0; 257]);
        assert_eq!(&output[264..], &[0x55; 9]);
    }
}
