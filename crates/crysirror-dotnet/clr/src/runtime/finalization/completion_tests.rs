use super::*;
fn runtime() -> (Runtime, usize) {
    let mut vm = Runtime::new();
    let a = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/FinalizationCompletionFixture.dll"
        ))
        .unwrap();
    (vm, a)
}
#[test]
fn failed_gc_keeps_physical_registration_count_and_suppression_bit() {
    let (mut vm, a) = runtime();
    let ty = "FinalizationCompletionFixtures.Cases";
    let object = vm
        .invoke_static(a, ty, "HostNew", &[Value::I32(2)])
        .unwrap()
        .unwrap()
        .as_object()
        .unwrap();
    let root = vm.heap.root(object).unwrap();
    vm.invoke_static(a, ty, "HostSuppress", &[Value::Object(object)])
        .unwrap();
    let stale = vm.new_object(&TypeHandle::builtin(28)).unwrap();
    vm.heap.collect(&[Value::Object(object)]).unwrap();
    let bad = vm.new_object(&TypeHandle::builtin(28)).unwrap();
    let ObjectData::Instance { ty, fields } = vm.heap.get_mut(bad).unwrap() else {
        unreachable!()
    };
    fields.insert(
        FieldHandle::new(usize::MAX, 1, ty.clone()),
        Value::Object(stale),
    );
    vm.transient_roots.push(Value::Object(bad));
    let before = vm.heap.stats();
    assert!(vm.collect_garbage().is_err());
    assert_eq!(vm.heap.stats(), before);
    assert_eq!(vm.finalization.registered[&object].count, 3);
    assert!(vm.finalization.suppressed.contains(&object));
    vm.transient_roots.clear();
    drop(root);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.pending_finalizer_count(), 2);
    assert_eq!(vm.run_pending_finalizers().unwrap(), 2);
}

#[test]
fn forged_gc_signatures_cannot_suppress_or_add_finalization_requests() {
    let (mut vm, a) = runtime();
    let object = vm
        .invoke_static(
            a,
            "FinalizationCompletionFixtures.Cases",
            "HostNew",
            &[Value::I32(0)],
        )
        .unwrap()
        .unwrap()
        .as_object()
        .unwrap();
    let method = ExternalMethod {
        owner: vm.builtin_type("System.GC"),
        name: "SuppressFinalize".into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: false,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params: vec![TypeSig::Object],
            return_type: TypeSig::Void,
        },
    };
    let mut bad = Vec::new();
    let mut e = method.clone();
    e.signature.has_this = true;
    bad.push(e);
    let mut e = method.clone();
    e.signature.explicit_this = true;
    bad.push(e);
    let mut e = method.clone();
    e.signature.return_type = TypeSig::Bool;
    bad.push(e);
    let mut e = method.clone();
    e.signature.params = vec![TypeSig::String];
    bad.push(e);
    let mut e = method.clone();
    e.signature.params = vec![TypeSig::ByRef(Box::new(TypeSig::Object))];
    bad.push(e);
    let mut e = method.clone();
    e.signature.generic_arity = 1;
    bad.push(e);
    let mut e = method.clone();
    e.method_args.push(TypeHandle::builtin(28));
    bad.push(e);
    let mut e = method.clone();
    e.signature.calling_convention = 5;
    bad.push(e);
    let mut e = method.clone();
    e.signature.sentinel = Some(0);
    bad.push(e);
    let mut e = method.clone();
    e.owner.generic_args.push(TypeHandle::builtin(28));
    bad.push(e);
    for e in bad {
        assert!(matches!(
            vm.gc_call(&e, &[Value::Object(object)]),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.finalization.registered[&object].count, 1);
        assert!(!vm.finalization.suppressed.contains(&object));
    }
}
