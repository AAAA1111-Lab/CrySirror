use super::*;

fn method(vm:&mut Runtime,name:&str,params:&[&str])->ExternalMethod {
    let ty=vm.builtin_type(ARRAY);
    for handle in vm.bcl_reflection_members(&ty).unwrap().unwrap(){
        let definition=vm.reflection_method_definition(&handle).unwrap();
        if definition.name!=name{continue;}
        let actual=definition.signature.params.iter().map(|s|{
            let ty=vm.resolve_sig(usize::MAX,s,&[],&[]).unwrap();vm.type_name(&ty).unwrap()
        }).collect::<Vec<_>>();
        if actual!=params{continue;}
        let CallTarget::External(method)=vm.reflection_call_target(&handle,&definition) else{panic!()};
        return method;
    }
    panic!("missing descriptor {name} {params:?}")
}
fn create(vm:&mut Runtime,len:i32)->ObjectRef{
    let receiver=object(vm,ARRAY,&[]).unwrap();
    let ctor=method(vm,".ctor",&["System.Int32","System.Boolean"]);
    call(vm,&ctor,&[Value::Object(receiver),Value::I32(len),Value::I32(1)]).unwrap().unwrap();
    receiver
}
fn snapshot(vm:&Runtime,object:ObjectRef)->(usize,i32,Vec<Value>){
    (length(vm,object).unwrap(),version(vm,object).unwrap(),vm.array_elements(&Value::Object(data(vm,object).unwrap())).unwrap())
}

#[test]
fn malformed_bitarray_signature_and_foreign_receivers_cannot_mutate(){
    let mut vm=Runtime::new();let a=create(&mut vm,33);
    let before=snapshot(&vm,a);
    let mut e=method(&mut vm,"Set",&["System.Int32","System.Boolean"]);
    e.signature.return_type=TypeSig::I4;
    assert!(call(&mut vm,&e,&[Value::Object(a),Value::I32(0),Value::I32(0)]).unwrap().is_err());
    assert_eq!(before,snapshot(&vm,a));
    assert!(vm.transient_roots.is_empty());
    let foreign=object(&mut vm,"System.Object",&[]).unwrap();
    let ctor=method(&mut vm,".ctor",&["System.Int32"]);
    assert!(call(&mut vm,&ctor,&[Value::Object(foreign),Value::I32(5)]).unwrap().is_err());
    match vm.heap.get(foreign).unwrap(){ObjectData::Instance{fields,..}=>assert!(fields.is_empty()),_=>panic!()}
    let and=method(&mut vm,"And",&[ARRAY]);
    assert!(call(&mut vm,&and,&[Value::Object(a),Value::Object(foreign)]).unwrap().is_err());
    assert_eq!(before,snapshot(&vm,a));
}

#[test]
fn bitarray_constructor_admits_all_fields_before_publication(){
    let mut probe=Runtime::new();
    probe.make_array(TypeHandle::builtin(8),vec![]).unwrap();
    let array_cost=probe.heap.resource_usage().unwrap().live_payload_bytes;
    let mut vm=Runtime::new();let receiver=object(&mut vm,ARRAY,&[]).unwrap();
    let root=vm.root(receiver).unwrap();let ctor=method(&mut vm,".ctor",&["System.Int32"]);
    let before=vm.heap.resource_usage().unwrap().live_payload_bytes;
    let mut limits=vm.heap.resource_limits().clone();limits.max_live_payload_bytes=Some(before+array_cost);
    vm.heap.set_resource_limits(limits).unwrap();
    assert!(matches!(call(&mut vm,&ctor,&[Value::Object(receiver),Value::I32(0)]).unwrap(),Err(Trap::Error(Error::ResourceLimit(_)))));
    match vm.heap.get(receiver).unwrap(){ObjectData::Instance{fields,..}=>assert!(fields.is_empty()),_=>panic!()}
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.resource_usage().unwrap().live_payload_bytes,before);
    assert_eq!(root.object(),receiver);
    vm.heap.set_resource_limits(Default::default()).unwrap();
    call(&mut vm,&ctor,&[Value::Object(receiver),Value::I32(0)]).unwrap().unwrap();
    assert_eq!(length(&vm,receiver).unwrap(),0);
}

#[test]
fn bitarray_allocation_and_work_rejection_preserve_state_and_output(){
    let mut vm=Runtime::new();let a=create(&mut vm,65);let before=snapshot(&vm,a);
    let not=method(&mut vm,"Not",&[]);
    let mut limits=vm.heap.resource_limits().clone();limits.max_live_objects=Some(vm.heap.stats().live_objects);
    vm.heap.set_resource_limits(limits).unwrap();
    assert!(matches!(call(&mut vm,&not,&[Value::Object(a)]).unwrap(),Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(snapshot(&vm,a),before);
    vm.heap.set_resource_limits(Default::default()).unwrap();
    let dest=vm.make_array(TypeHandle::builtin(5),vec![Value::I32(165);9]).unwrap();
    let copy=method(&mut vm,"CopyTo",&["System.Array","System.Int32"]);
    vm.config.max_steps=Some(vm.steps);
    assert!(matches!(call(&mut vm,&copy,&[Value::Object(a),Value::Object(dest),Value::I32(0)]).unwrap(),Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(vm.array_elements(&Value::Object(dest)).unwrap(),vec![Value::I32(165);9]);
    assert_eq!(snapshot(&vm,a),before);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn bitarray_enumerator_is_a_traced_owner_root(){
    let mut vm=Runtime::new();let a=create(&mut vm,65);
    let e=method(&mut vm,"GetEnumerator",&[]);
    let Value::Object(iterator)=call(&mut vm,&e,&[Value::Object(a)]).unwrap().unwrap().unwrap() else{panic!()};
    let root=vm.root(iterator).unwrap();
    vm.collect_garbage().unwrap();
    assert_eq!(length(&vm,a).unwrap(),65);
    assert_eq!(word(&vm,a,2).unwrap(),1);
    drop(root);vm.collect_garbage().unwrap();
    assert!(vm.heap.get(a).is_err());assert!(vm.heap.get(iterator).is_err());
}
