//! Host checks complement the independent managed reference corpus.
use super::*;
fn method(
    ty: &TypeHandle,
    name: &str,
    params: Vec<TypeSig>,
    result: TypeSig,
    has_this: bool,
) -> ExternalMethod {
    ExternalMethod {
        owner: ty.clone(),
        name: name.into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this,
            explicit_this: false,
            generic_arity: 0,
            return_type: result,
            params,
            calling_convention: 0,
            sentinel: None,
        },
    }
}
fn construct(
    vm: &mut Runtime,
    name: &str,
    element: Option<TypeHandle>,
) -> (TypeHandle, Value, RootedObject) {
    let mut ty = vm.builtin_type(name);
    ty.generic_args = element.into_iter().collect();
    let value = Value::Object(vm.new_object(&ty).unwrap());
    let root = vm.heap.root(value.as_object().unwrap()).unwrap();
    vm.collections_extra_call(
        &method(&ty, ".ctor", vec![], TypeSig::Void, true),
        std::slice::from_ref(&value),
    )
    .unwrap()
    .unwrap();
    (ty, value, root)
}
#[test]
fn dev29_collections_reject_forged_signatures_before_mutation() {
    let mut vm = Runtime::new();
    let (ty, value, _root) = construct(
        &mut vm,
        "System.Collections.ObjectModel.Collection`1",
        Some(TypeHandle::builtin(28)),
    );
    let item = Value::Object(vm.string("not retained after rejected Add").unwrap());
    let add = method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Void, true);
    let mut cases = Vec::new();
    let mut m = add.clone();
    m.signature.return_type = TypeSig::I4;
    cases.push(m);
    let mut m = add.clone();
    m.signature.params[0] = TypeSig::I4;
    cases.push(m);
    let mut m = add.clone();
    m.signature.generic_arity = 1;
    cases.push(m);
    let mut m = add.clone();
    m.signature.calling_convention = 5;
    cases.push(m);
    let mut m = add.clone();
    m.signature.explicit_this = true;
    cases.push(m);
    let mut m = add.clone();
    m.signature.sentinel = Some(0);
    cases.push(m);
    let mut m = add.clone();
    m.owner.generic_args[0] = TypeHandle::builtin(8);
    cases.push(m);
    let mut m = add.clone();
    m.owner = vm.builtin_type("System.Collections.Generic.IReadOnlyCollection`1");
    m.owner.generic_args = ty.generic_args.clone();
    cases.push(m);
    let state = vm.heap.get(value.as_object().unwrap()).unwrap().clone();
    let stats = vm.heap.stats();
    for m in cases {
        assert!(matches!(
            vm.collections_extra_call(&m, &[value.clone(), item.clone()])
                .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.get(value.as_object().unwrap()).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(item.as_object().unwrap()));
}
#[test]
fn dev29_collection_removal_releases_managed_references() {
    let mut vm = Runtime::new();
    let (ty, value, _root) = construct(
        &mut vm,
        "System.Collections.ObjectModel.Collection`1",
        Some(TypeHandle::builtin(28)),
    );
    let text = vm.string("only collection owns this string").unwrap();
    vm.collections_extra_call(
        &method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Void, true),
        &[value.clone(), Value::Object(text)],
    )
    .unwrap()
    .unwrap();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(text));
    vm.collections_extra_call(
        &method(&ty, "RemoveAt", vec![TypeSig::I4], TypeSig::Void, true),
        &[value, Value::I32(0)],
    )
    .unwrap()
    .unwrap();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(text));
}
#[test]
fn dev29_arraylist_repeat_honors_host_execution_budget_before_allocating() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_steps: Some(1000),
        ..RuntimeConfig::default()
    });
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/Dev29CollectionsFixture.dll"
        ))
        .unwrap();
    let outcome = vm.invoke_static(
        assembly,
        "Dev29CollectionsFixtures.Cases",
        "ResourceHugeRepeat",
        &[],
    );
    assert!(
        matches!(outcome, Err(Error::ResourceLimit(_))),
        "{outcome:?}"
    );
}

#[test]
fn dev29_arraylist_heap_budget_rejects_huge_repeat_without_instruction_limit() {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/Dev29CollectionsFixture.dll"
        ))
        .unwrap();
    vm.heap
        .set_resource_limits(crate::resource_limits::HeapResourceLimits {
            max_array_elements: Some(1000),
            ..Default::default()
        })
        .unwrap();
    let outcome = vm.invoke_static(
        assembly,
        "Dev29CollectionsFixtures.Cases",
        "ResourceHugeRepeat",
        &[],
    );
    assert!(
        matches!(outcome, Err(Error::ResourceLimit(_))),
        "{outcome:?}"
    );
}
