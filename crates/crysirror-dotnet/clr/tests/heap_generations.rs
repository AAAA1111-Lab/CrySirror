// SPDX-License-Identifier: MPL-2.0
//! Generational collection invariants of the managed heap.
use unity_clr::heap::Heap;
use unity_clr::value::{ObjectData, ObjectRef, TypeHandle, Value};

fn array(elements: Vec<Value>) -> ObjectData {
    ObjectData::Array { element_type: TypeHandle::builtin(14), lengths: vec![elements.len()], lower_bounds: vec![0], elements: elements.into() }
}

#[test]
fn minor_collection_keeps_young_objects_reachable_from_written_old_objects() {
    let mut heap = Heap::new();
    let old = heap.allocate(array(vec![Value::Null])).unwrap();
    let unrelated_old = heap.allocate(array(vec![Value::Null])).unwrap();
    heap.collect(&[Value::Object(old), Value::Object(unrelated_old)]).unwrap();
    assert_eq!(heap.young_object_count(), 0);
    // Young: one stored into the old array, one only referenced by it,
    // one unreachable.
    let leaf = heap.allocate(ObjectData::String(vec![1])).unwrap();
    let kept = heap.allocate(array(vec![Value::Object(leaf)])).unwrap();
    let garbage = heap.allocate(ObjectData::String(vec![2])).unwrap();
    let ObjectData::Array { elements, .. } = heap.get_mut(old).unwrap() else { unreachable!() };
    elements.set(0, Value::Object(kept)).unwrap();
    // Old objects are live without being roots of a minor collection.
    let stats = heap.collect_young(&[]).unwrap();
    assert_eq!(stats.reclaimed_objects, 1);
    assert!(heap.is_live(old) && heap.is_live(unrelated_old) && heap.is_live(kept) && heap.is_live(leaf));
    assert!(!heap.is_live(garbage));
    // Promoted survivors are old: a later minor collection keeps them
    // without the (now cleared) remembered entry.
    heap.collect_young(&[]).unwrap();
    assert!(heap.is_live(kept) && heap.is_live(leaf));
    // Unlinking an old reference is visible only to a full collection.
    let ObjectData::Array { elements, .. } = heap.get_mut(old).unwrap() else { unreachable!() };
    elements.set(0, Value::Null).unwrap();
    heap.collect_young(&[]).unwrap();
    assert!(heap.is_live(kept));
    heap.collect(&[Value::Object(old)]).unwrap();
    assert!(!heap.is_live(kept) && !heap.is_live(leaf) && !heap.is_live(unrelated_old));
}

#[test]
fn minor_collection_keeps_retained_objects_and_rolls_back_on_bad_edges() {
    let mut heap = Heap::new();
    let retained = heap.allocate(ObjectData::String(vec![4])).unwrap();
    heap.collect_young(&[Value::Object(retained)]).unwrap();
    assert!(heap.is_live(retained));
    let young = heap.allocate(ObjectData::String(vec![5])).unwrap();
    let stale = ObjectRef { generation: young.generation + 7, ..young };
    assert!(heap.collect_young(&[Value::Object(stale)]).is_err());
    assert!(heap.is_live(young));
    assert_eq!(heap.young_object_count(), 1);
}


#[test]
fn nested_type_arguments_are_charged_for_each_owner_and_array() {
    use std::mem::size_of;
    use unity_clr::value::{FieldHandle, FieldMap};
    let mut inner = TypeHandle::new(0, 1);
    inner.generic_args = vec![TypeHandle::builtin(8)].into();
    let mut owner = TypeHandle::new(0, 2);
    owner.generic_args = vec![inner, TypeHandle::builtin(12)].into();
    let mut fields = FieldMap::new();
    for token in 1..=2 {
        fields.insert(FieldHandle::new(0, token, owner.clone()), Value::Null);
    }
    let mut heap = Heap::new();
    heap.allocate(ObjectData::Instance { ty: owner.clone(), fields }).unwrap();
    let type_cost = 3 * size_of::<TypeHandle>();
    let instance_cost = size_of::<ObjectData>() + 3 * type_cost
        + 2 * (size_of::<FieldHandle>() + size_of::<Value>());
    assert_eq!(heap.resource_usage().unwrap().live_payload_bytes, instance_cost);
    let array_cost = size_of::<ObjectData>() + type_cost + size_of::<usize>() + size_of::<isize>();
    let mut limits = heap.resource_limits().clone();
    limits.max_live_payload_bytes = Some(instance_cost + array_cost - 1);
    heap.set_resource_limits(limits.clone()).unwrap();
    assert!(heap.check_array_allocation_for_type(&owner, 0, 1, &Value::Null).is_err());
    limits.max_live_payload_bytes = Some(instance_cost + array_cost);
    heap.set_resource_limits(limits).unwrap();
    heap.check_array_allocation_for_type(&owner, 0, 1, &Value::Null).unwrap();
    heap.allocate(ObjectData::Array {
        element_type: owner,
        lengths: vec![0],
        lower_bounds: vec![0],
        elements: Vec::<Value>::new().into(),
    }).unwrap();
    assert_eq!(heap.resource_usage().unwrap().live_payload_bytes, instance_cost + array_cost);
}

#[test]
fn replacement_validates_edges_dimensions_and_late_payload_limits() {
    let mut heap = Heap::new();
    let owner = heap.allocate(array(vec![])).unwrap();
    let dead = heap.allocate(ObjectData::String(vec![65])).unwrap();
    heap.collect(&[Value::Object(owner)]).unwrap();
    assert!(heap.replace_data(owner, array(vec![Value::Object(dead)])).is_err());
    let mut limits = heap.resource_limits().clone();
    limits.max_array_elements = Some(1);
    heap.set_resource_limits(limits.clone()).unwrap();
    assert!(heap.replace_data(owner, array(vec![Value::Null; 2])).is_err());
    heap.replace_data(owner, array(vec![Value::Null])).unwrap();
    let bytes = heap.resource_usage().unwrap().live_payload_bytes;
    limits.max_array_elements = None;
    limits.max_object_payload_bytes = Some(bytes);
    heap.set_resource_limits(limits).unwrap();
    assert!(heap.replace_data(owner, array(vec![Value::Null; 2])).is_err());
    assert_eq!(heap.resource_usage().unwrap().live_payload_bytes, bytes);
}
