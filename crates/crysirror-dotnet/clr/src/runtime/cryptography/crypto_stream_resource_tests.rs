use super::*;
use crate::resource_limits::HeapResourceLimits;
#[test]
fn crypto_stream_buffer_budget_rejects_before_unbounded_host_allocation() {
    let mut vm = Runtime::new();
    vm.heap
        .set_resource_limits(HeapResourceLimits {
            max_array_elements: Some(32),
            ..Default::default()
        })
        .unwrap();
    let before = vm.heap.resource_usage().unwrap();
    for length in [33, usize::MAX] {
        assert!(matches!(
            zero(&mut vm, length),
            Err(Trap::Error(Error::ResourceLimit(_)))
        ));
        assert_eq!(vm.heap.resource_usage().unwrap(), before);
    }
}
#[test]
fn crypto_stream_constructor_second_buffer_failure_has_no_published_state() {
    for extra in 0..=1 {
        let mut vm = Runtime::new();
        let stream = new(&mut vm, "System.IO.MemoryStream", &[]).unwrap();
        let stream_ctor = ExternalMethod {
            owner: vm.builtin_type(STREAM),
            name: ".ctor".into(),
            assembly: usize::MAX,
            method_args: vec![],
            method_token: None,
            signature: MethodSig {
                has_this: true,
                explicit_this: false,
                generic_arity: 0,
                calling_convention: 0,
                sentinel: None,
                params: vec![],
                return_type: TypeSig::Void,
            },
        };
        // Initialize actual MemoryStream through its existing implementation.
        let mut stream_ctor = stream_ctor;
        stream_ctor.owner = vm.builtin_type("System.IO.MemoryStream");

        vm.call_external(&stream_ctor, &[stream.clone()]).unwrap();
        let transform = new(
            &mut vm,
            "System.Security.Cryptography.UniversalCryptoEncryptor",
            &[],
        )
        .unwrap();
        let target = new(&mut vm, NAME, &[]).unwrap();
        let ctor = ExternalMethod {
            owner: vm.builtin_type(NAME),
            name: ".ctor".into(),
            assembly: usize::MAX,
            method_args: vec![],
            method_token: None,
            signature: MethodSig {
                has_this: true,
                explicit_this: false,
                generic_arity: 0,
                calling_convention: 0,
                sentinel: None,
                params: vec![],
                return_type: TypeSig::Void,
            },
        };
        let live = vm.heap.resource_usage().unwrap().live_objects;
        vm.heap
            .set_resource_limits(HeapResourceLimits {
                max_live_objects: Some(live + extra),
                ..Default::default()
            })
            .unwrap();
        let result = call(
            &mut vm,
            &ctor,
            &[target.clone(), stream, transform, Value::I32(1)],
            &[STREAM.into(), TRANSFORM.into(), MODE.into()],
            VOID,
        );
        assert!(
            matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
            "extra={extra}: {result:?}"
        );
        for token in [INPUT, OUTPUT, INNER, XFORM] {
            assert!(matches!(get(&vm, &target, token).unwrap(), Value::Null));
        }
    }
}
