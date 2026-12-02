use super::*;
use crate::resource_limits::HeapResourceLimits;
fn method(vm: &mut Runtime, owner: &str, name: &str) -> ExternalMethod {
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
            params: vec![],
            return_type: TypeSig::Void,
        },
    }
}
fn receiver(vm: &mut Runtime) -> Value {
    let r = new(vm, IMPL, &[]).unwrap();
    init(vm, &r, true).unwrap();
    let key = bytes(vm, &[3; 16]).unwrap();
    let iv = bytes(vm, &[5; 16]).unwrap();
    put(vm, &r, &[(S_KEY, key), (S_KEY_SIZE, int(128)), (S_IV, iv)]).unwrap();
    r
}
fn limit(vm: &mut Runtime, extra: usize) {
    let live = vm.heap.resource_usage().unwrap().live_objects;
    vm.heap
        .set_resource_limits(HeapResourceLimits {
            max_live_objects: Some(live + extra),
            ..Default::default()
        })
        .unwrap();
}
fn limited<T: std::fmt::Debug>(result: VmResult<T>) {
    assert!(
        matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
        "{result:?}"
    );
}
fn snapshot(vm: &Runtime, r: &Value) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    (
        stored(vm, r, S_KEY).unwrap(),
        stored(vm, r, S_CHAIN).unwrap(),
        stored(vm, r, S_HELD).unwrap(),
    )
}
#[test]
fn aes_key_copy_rejection_preserves_existing_key_and_keysize() {
    let mut vm = Runtime::new();
    let r = receiver(&mut vm);
    let next = bytes(&mut vm, &[7; 32]).unwrap();
    let e = method(&mut vm, IMPL, "set_Key");
    let before = stored(&vm, &r, S_KEY).unwrap();
    limit(&mut vm, 0);
    limited(call(
        &mut vm,
        &e,
        &[r.clone(), next],
        &[BYTE_ARRAY.into()],
        VOID,
        IMPL,
    ));
    assert_eq!(stored(&vm, &r, S_KEY).unwrap(), before);
    assert_eq!(number(&vm, &r, S_KEY_SIZE).unwrap(), 128);
}
#[test]
fn aes_transform_partial_construction_does_not_mutate_algorithm() {
    for extra in 0..=2 {
        let mut vm = Runtime::new();
        let r = receiver(&mut vm);
        let before = (
            stored(&vm, &r, S_KEY).unwrap(),
            stored(&vm, &r, S_IV).unwrap(),
        );
        limit(&mut vm, extra);
        limited(make_transform(
            &mut vm,
            &r,
            vec![7; 16],
            Some(vec![8; 16]),
            true,
        ));
        assert_eq!(
            (
                stored(&vm, &r, S_KEY).unwrap(),
                stored(&vm, &r, S_IV).unwrap()
            ),
            before
        );
    }
}
#[test]
fn aes_decrypt_held_block_allocation_rejection_keeps_chaining_and_output() {
    let mut vm = Runtime::new();
    let r = receiver(&mut vm);
    let t = make_transform(&mut vm, &r, vec![3; 16], Some(vec![5; 16]), false).unwrap();
    let input = bytes(&mut vm, &[7; 16]).unwrap();
    let output = bytes(&mut vm, &[0x55; 16]).unwrap();
    let e = method(&mut vm, DEC, "TransformBlock");
    let before = snapshot(&vm, &t);
    limit(&mut vm, 1);
    limited(transform_call(
        &mut vm,
        &e,
        &[t.clone(), input, int(0), int(16), output.clone(), int(0)],
        &[
            BYTE_ARRAY.into(),
            INT.into(),
            INT.into(),
            BYTE_ARRAY.into(),
            INT.into(),
        ],
        INT,
    ));
    assert_eq!(snapshot(&vm, &t), before);
    assert_eq!(vm.io_bytes(&output).unwrap(), [0x55; 16]);
}
#[test]
fn aes_transform_final_resource_abort_does_not_advance_or_reset() {
    let mut vm = Runtime::new();
    let r = receiver(&mut vm);
    let t = make_transform(&mut vm, &r, vec![3; 16], Some(vec![5; 16]), true).unwrap();
    let input = bytes(&mut vm, &[7; 16]).unwrap();
    let output = bytes(&mut vm, &[0; 16]).unwrap();
    let block = method(&mut vm, ENC, "TransformBlock");
    transform_call(
        &mut vm,
        &block,
        &[t.clone(), input.clone(), int(0), int(16), output, int(0)],
        &[
            BYTE_ARRAY.into(),
            INT.into(),
            INT.into(),
            BYTE_ARRAY.into(),
            INT.into(),
        ],
        INT,
    )
    .unwrap();
    let before = snapshot(&vm, &t);
    let final_method = method(&mut vm, ENC, "TransformFinalBlock");
    limit(&mut vm, 0);
    limited(transform_call(
        &mut vm,
        &final_method,
        &[t.clone(), input.clone(), int(0), int(16)],
        &[BYTE_ARRAY.into(), INT.into(), INT.into()],
        BYTE_ARRAY,
    ));
    assert_eq!(snapshot(&vm, &t), before);
    vm.heap.set_resource_limits(Default::default()).unwrap();
    vm.config.max_steps = Some(vm.steps);
    limited(transform_call(
        &mut vm,
        &final_method,
        &[t.clone(), input, int(0), int(16)],
        &[BYTE_ARRAY.into(), INT.into(), INT.into()],
        BYTE_ARRAY,
    ));
    assert_eq!(snapshot(&vm, &t), before);
}
