use super::*;
use std::collections::BTreeSet;

fn set(vm: &mut Runtime) -> (TypeHandle, ObjectRef, RootedObject) {
    let ty = vm.ordered_generic(SET, &[TypeHandle::builtin(8)]);
    let object = vm.ordered_instance(ty.clone(), vec![]).unwrap();
    let root = vm.heap.root(object).unwrap();
    vm.ordered_initialize(object, Value::Null).unwrap();
    (ty, object, root)
}
fn method(owner: &TypeHandle, name: &str, params: Vec<TypeSig>, result: TypeSig) -> ExternalMethod {
    ExternalMethod {
        owner: owner.clone(),
        name: name.into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
    }
}
fn validate(
    vm: &Runtime,
    node: Option<ObjectRef>,
    parent: Option<ObjectRef>,
    items: &mut Vec<i32>,
) -> i32 {
    let Some(node) = node else { return 0 };
    assert_eq!(vm.ordered_link(node, PARENT).unwrap(), parent);
    let left = validate(vm, vm.ordered_link(node, LEFT).unwrap(), Some(node), items);
    items.push(vm.ordered_number(node, KEY).unwrap());
    let right = validate(vm, vm.ordered_link(node, RIGHT).unwrap(), Some(node), items);
    assert!(
        (left - right).abs() <= 1,
        "AVL child heights differ: {left}/{right}"
    );
    let height = left.max(right) + 1;
    assert_eq!(vm.ordered_number(node, HEIGHT).unwrap(), height);
    height
}
fn validate_set(vm: &Runtime, object: ObjectRef, expected: &BTreeSet<i32>) {
    let mut items = vec![];
    let height = validate(vm, vm.ordered_link(object, ROOT).unwrap(), None, &mut items);
    assert_eq!(items, expected.iter().copied().collect::<Vec<_>>());
    assert_eq!(
        vm.ordered_number(object, COUNT).unwrap(),
        items.len() as i32
    );
    let logarithm = usize::BITS - (items.len() + 1).leading_zeros();
    assert!(
        height <= 2 * logarithm as i32,
        "tree height is not logarithmic"
    );
}

#[test]
fn avl_rotations_parent_links_heights_and_order_survive_mixed_deletion() {
    for mode in 0..3 {
        let mut vm = Runtime::new();
        let (ty, object, _root) = set(&mut vm);
        let mut expected = BTreeSet::new();
        for i in 0..257 {
            let key = match mode {
                0 => i,
                1 => 256 - i,
                _ => i * 97 % 257,
            };
            assert!(vm
                .ordered_add(object, &ty, Value::I32(key), Value::Null)
                .unwrap());
            expected.insert(key);
            if i % 19 == 0 {
                validate_set(&vm, object, &expected);
            }
        }
        validate_set(&vm, object, &expected);
        for i in 0..257 {
            let key = i * 173 % 257;
            assert!(vm.ordered_remove(object, &ty, &Value::I32(key)).unwrap());
            expected.remove(&key);
            if i % 13 == 0 {
                validate_set(&vm, object, &expected);
            }
        }
        validate_set(&vm, object, &expected);
    }
}

#[test]
fn node_allocation_failure_preserves_links_members_and_balance() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(4),
    });
    let (ty, object, _root) = set(&mut vm);
    for key in [1, 2, 3] {
        vm.ordered_add(object, &ty, Value::I32(key), Value::Null)
            .unwrap();
    }
    let root = vm.ordered_get(object, ROOT).unwrap();
    let result = vm.ordered_add(object, &ty, Value::I32(4), Value::Null);
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(vm.ordered_get(object, ROOT).unwrap(), root);
    validate_set(&vm, object, &BTreeSet::from([1, 2, 3]));
}

#[test]
fn failed_tree_clone_publishes_no_partial_root() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(7),
    });
    let (ty, source, _source_root) = set(&mut vm);
    for key in [1, 2, 3] {
        vm.ordered_add(source, &ty, Value::I32(key), Value::Null)
            .unwrap();
    }
    let (_, target, _target_root) = set(&mut vm);
    let state = vm.heap.get(target).unwrap().clone();
    assert!(matches!(
        vm.ordered_clone_tree(source, target),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.heap.get(target).unwrap(), &state);
    validate_set(&vm, source, &BTreeSet::from([1, 2, 3]));
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 5);
}

#[test]
fn removed_and_cleared_nodes_release_values_and_unrooted_cycles() {
    let mut vm = Runtime::new();
    let ty = vm.ordered_generic(DICT, &[TypeHandle::builtin(8), TypeHandle::builtin(28)]);
    let object = vm.ordered_instance(ty.clone(), vec![]).unwrap();
    let root = vm.heap.root(object).unwrap();
    vm.ordered_initialize(object, Value::Null).unwrap();
    let a = vm.string("node a retains this").unwrap();
    let b = vm.string("node b retains this").unwrap();
    vm.ordered_add(object, &ty, Value::I32(1), Value::Object(a))
        .unwrap();
    vm.ordered_add(object, &ty, Value::I32(2), Value::Object(b))
        .unwrap();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(a) && vm.heap.is_live(b));
    vm.ordered_remove(object, &ty, &Value::I32(1)).unwrap();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(a) && vm.heap.is_live(b));
    vm.ordered_clear(object).unwrap();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(b));
    vm.ordered_add(object, &ty, Value::I32(3), Value::Object(object))
        .unwrap();
    drop(root);
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(object));
}

#[test]
fn malformed_overloads_and_range_view_rejection_preserve_receiver_state() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = set(&mut vm);
    vm.ordered_add(object, &ty, Value::I32(1), Value::Null)
        .unwrap();
    let correct = method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Bool);
    let mut wrong_return = correct.clone();
    wrong_return.signature.return_type = TypeSig::Void;
    let mut wrong_param = correct.clone();
    wrong_param.signature.params[0] = TypeSig::String;
    let mut wrong_static = correct.clone();
    wrong_static.signature.has_this = false;
    let mut wrong_generic = correct.clone();
    wrong_generic.signature.generic_arity = 1;
    let mut wrong_args = correct.clone();
    wrong_args.method_args.push(TypeHandle::builtin(8));
    let mut wrong_cc = correct.clone();
    wrong_cc.signature.calling_convention = 5;
    let mut wrong_this = correct.clone();
    wrong_this.signature.explicit_this = true;
    let mut wrong_sentinel = correct.clone();
    wrong_sentinel.signature.sentinel = Some(0);
    let mut wrong_owner = correct.clone();
    wrong_owner.owner.generic_args[0] = TypeHandle::builtin(14);
    let mut wrong_slot = correct.clone();
    wrong_slot.owner = vm.ordered_generic(
        "System.Collections.Generic.IReadOnlyCollection`1",
        &ty.generic_args,
    );
    let mut wrong_interface_return = correct.clone();
    wrong_interface_return.owner =
        vm.ordered_generic("System.Collections.Generic.ICollection`1", &ty.generic_args);
    let state = vm.heap.get(object).unwrap().clone();
    let stats = vm.heap.stats();
    for entry in [
        wrong_return,
        wrong_param,
        wrong_static,
        wrong_generic,
        wrong_args,
        wrong_cc,
        wrong_this,
        wrong_sentinel,
        wrong_owner,
        wrong_slot,
        wrong_interface_return,
    ] {
        let result = vm
            .ordered_collections_call(&entry, &[Value::Object(object), Value::I32(2)])
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(vm.heap.get(object).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/OrderedCollectionsFixture.dll"
        ))
        .unwrap();
    let token = vm.assemblies[assembly]
        .type_refs
        .iter()
        .find(|t| t.namespace == "System.Collections.Generic" && t.name == "SortedSet`1")
        .unwrap()
        .token;
    let mut range = method(
        &ty,
        "GetViewBetween",
        vec![TypeSig::Var(0), TypeSig::Var(0)],
        TypeSig::GenericInst {
            is_value_type: false,
            base: token,
            args: vec![TypeSig::Var(0)],
        },
    );
    range.assembly = assembly;
    assert!(matches!(
        vm.ordered_collections_call(
            &range,
            &[Value::Object(object), Value::I32(0), Value::I32(2)]
        )
        .unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert_eq!(vm.heap.get(object).unwrap(), &state);
    validate_set(&vm, object, &BTreeSet::from([1]));

    let dict_ty = vm.ordered_generic(DICT, &[TypeHandle::builtin(8), TypeHandle::builtin(8)]);
    let dict = vm.ordered_instance(dict_ty.clone(), vec![]).unwrap();
    let _dict_root = vm.heap.root(dict).unwrap();
    vm.ordered_initialize(dict, Value::Null).unwrap();
    let mut invalid_add = method(
        &dict_ty,
        "Add",
        vec![TypeSig::Var(0), TypeSig::Var(1)],
        TypeSig::Bool,
    );
    let state = vm.heap.get(dict).unwrap().clone();
    let stats = vm.heap.stats();
    for wrong_closure in [false, true] {
        if wrong_closure {
            invalid_add.signature.return_type = TypeSig::Void;
            invalid_add.owner.generic_args[1] = TypeHandle::builtin(14);
        }
        assert!(matches!(
            vm.ordered_collections_call(
                &invalid_add,
                &[Value::Object(dict), Value::I32(1), Value::I32(2)]
            )
            .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.get(dict).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }
    for (suffix, name, result) in [
        ("+KeyCollection", "Remove", TypeSig::Bool),
        ("+KeyCollection", "get_IsReadOnly", TypeSig::Bool),
        ("+ValueCollection", "Contains", TypeSig::Bool),
    ] {
        let view_ty = vm.ordered_generic(&(String::from(DICT) + suffix), &dict_ty.generic_args);
        let view = vm
            .ordered_instance(view_ty.clone(), vec![(OWNER, Value::Object(dict))])
            .unwrap();
        let getter = name.starts_with("get_");
        let params = if getter {
            vec![]
        } else {
            vec![TypeSig::Var(0)]
        };
        let args = if getter {
            vec![Value::Object(view)]
        } else {
            vec![Value::Object(view), Value::I32(1)]
        };
        let state = vm.heap.get(view).unwrap().clone();
        let stats = vm.heap.stats();
        assert!(matches!(
            vm.ordered_collections_call(&method(&view_ty, name, params, result), &args)
                .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.get(view).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }
    let pair_ty = vm.ordered_generic(PAIR, &dict_ty.generic_args);
    let pair = vm.ordered_pair(&pair_ty, Value::I32(1), Value::I32(2));
    let boxed = vm
        .heap
        .allocate(ObjectData::Boxed {
            ty: pair_ty.clone(),
            value: pair,
        })
        .unwrap();
    let state = vm.heap.get(boxed).unwrap().clone();
    assert!(matches!(
        vm.ordered_collections_call(
            &method(
                &pair_ty,
                ".ctor",
                vec![TypeSig::String, TypeSig::I4],
                TypeSig::Void
            ),
            &[Value::Object(boxed), Value::Null, Value::I32(3)]
        )
        .unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert_eq!(vm.heap.get(boxed).unwrap(), &state);
}
