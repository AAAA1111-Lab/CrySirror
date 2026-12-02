use super::*;
use crate::resource_limits::HeapResourceLimits;
include!("../../../tests/fixtures/dev26r_kdf_methods.rs");

fn fake(vm: &mut Runtime, owner: &str, name: &str, instance: bool) -> ExternalMethod {
    ExternalMethod {owner:vm.builtin_type(owner),name:name.into(),assembly:usize::MAX,
        method_args:vec![],method_token:None,signature:MethodSig {has_this:instance,
            explicit_this:false,generic_arity:0,calling_convention:0,sentinel:None,
            params:vec![],return_type:TypeSig::Void}}
}
fn pattern(length: usize) -> Vec<u8> {(0..length).map(|i|(i*37+11) as u8).collect()}
fn params(names: &[&str]) -> Vec<String> {names.iter().map(|s|s.to_string()).collect()}
fn create(vm: &mut Runtime) -> Value {
    let receiver=new(vm,RFC2898,&[]).unwrap();
    let password=bytes(vm,&pattern(13)).unwrap();
    let salt=bytes(vm,&pattern(9)).unwrap();
    let name=algorithm_value(vm,"SHA256").unwrap();
    let method=fake(vm,RFC2898,".ctor",true);
    constructor(vm,&method,&[receiver.clone(),password,salt,Value::I32(3),name],
        &params(&[BYTE_ARRAY,BYTE_ARRAY,INT,ALGORITHM_NAME])).unwrap();receiver
}
fn cursor(vm: &Runtime, receiver: &Value) -> (i64,Vec<u8>) {
    (get(vm,receiver,BLOCK).unwrap().as_i64().unwrap(),vm.io_bytes(&get(vm,receiver,REMAINDER).unwrap()).unwrap())
}
fn output(vm: &mut Runtime, receiver: &Value, count: i32) -> Vec<u8> {
    let value=get_bytes(vm,receiver,count).unwrap().unwrap();vm.io_bytes(&value).unwrap()
}
fn expected() -> Vec<u8> {
    let (_,_,value)=DEV26R_KDF_CASES.iter().find(|(assembly,method,_)|*assembly=="Dev26RKdfFixture.dll"&&*method=="ConstructorBytes").unwrap();
    value.split('|').last().unwrap().as_bytes().chunks_exact(2).map(|pair| {
        let digit=|b:u8|if b<=b'9' {b-b'0'} else {b-b'A'+10};digit(pair[0])*16+digit(pair[1])
    }).collect()
}
fn limited(value: VmResult<Option<Value>>) {
    assert!(matches!(value,Err(Trap::Error(Error::ResourceLimit(_)))),"{value:?}");
}

#[test]
fn work_rejection_preserves_existing_pbkdf_cursor() {
    let mut vm=Runtime::new();let receiver=create(&mut vm);
    assert_eq!(output(&mut vm,&receiver,3),expected()[..3]);
    let before=cursor(&vm,&receiver);
    vm.config.max_steps=Some(vm.steps);
    limited(get_bytes(&mut vm,&receiver,37));
    assert_eq!(cursor(&vm,&receiver),before);
    vm.config.max_steps=None;
    assert_eq!(output(&mut vm,&receiver,37),expected()[3..40]);
}

#[test]
fn failed_second_managed_allocation_does_not_publish_cursor() {
    let mut vm=Runtime::new();let receiver=create(&mut vm);
    output(&mut vm,&receiver,3);let before=cursor(&vm,&receiver);
    let count=vm.heap.resource_usage().unwrap().live_objects;
    vm.heap.set_resource_limits(HeapResourceLimits {max_live_objects:Some(count+1),..Default::default()}).unwrap();
    limited(get_bytes(&mut vm,&receiver,37));
    assert_eq!(vm.heap.resource_usage().unwrap().live_objects,count+1,"returned array was admitted before remainder allocation failed");
    assert_eq!(cursor(&vm,&receiver),before);
    vm.heap.set_resource_limits(Default::default()).unwrap();
    assert_eq!(output(&mut vm,&receiver,37),expected()[3..40]);
}

#[test]
fn failed_constructor_allocation_keeps_receiver_uninitialized() {
    let mut vm=Runtime::new();let receiver=new(&mut vm,RFC2898,&[]).unwrap();
    let password=bytes(&mut vm,&pattern(13)).unwrap();let salt=bytes(&mut vm,&pattern(9)).unwrap();
    let name=algorithm_value(&mut vm,"SHA256").unwrap();let method=fake(&mut vm,RFC2898,".ctor",true);
    let count=vm.heap.resource_usage().unwrap().live_objects;
    vm.heap.set_resource_limits(HeapResourceLimits {max_live_objects:Some(count+1),..Default::default()}).unwrap();
    limited(constructor(&mut vm,&method,&[receiver.clone(),password,salt,Value::I32(3),name],
        &params(&[BYTE_ARRAY,BYTE_ARRAY,INT,ALGORITHM_NAME])));
    assert_eq!(vm.heap.resource_usage().unwrap().live_objects,count+1);
    for token in [STATE,SALT,ALGORITHM,ITERATIONS,BLOCK,REMAINDER] {
        assert!(matches!(get(&vm,&receiver,token).unwrap(),Value::Null));
    }
}

#[test]
fn salt_setter_allocation_failure_preserves_salt_and_cursor() {
    let mut vm=Runtime::new();let receiver=create(&mut vm);output(&mut vm,&receiver,3);
    let replacement=bytes(&mut vm,&pattern(27)).unwrap();let method=fake(&mut vm,RFC2898,"set_Salt",true);
    let before=cursor(&vm,&receiver);let old_salt=vm.io_bytes(&get(&vm,&receiver,SALT).unwrap()).unwrap();
    let count=vm.heap.resource_usage().unwrap().live_objects;
    vm.heap.set_resource_limits(HeapResourceLimits {max_live_objects:Some(count+1),..Default::default()}).unwrap();
    limited(call(&mut vm,&method,&[receiver.clone(),replacement],&params(&[BYTE_ARRAY]),VOID,RFC2898));
    assert_eq!(cursor(&vm,&receiver),before);
    assert_eq!(vm.io_bytes(&get(&vm,&receiver,SALT).unwrap()).unwrap(),old_salt);
    vm.heap.set_resource_limits(Default::default()).unwrap();
    assert_eq!(output(&mut vm,&receiver,37),expected()[3..40]);
}

#[test]
fn long_prk_and_info_are_charged_before_output_mutation() {
    let mut vm=Runtime::new();
    let name=algorithm_value(&mut vm,"SHA256").unwrap();
    let key=bytes(&mut vm,&pattern(4097)).unwrap();let info=bytes(&mut vm,&pattern(4097)).unwrap();
    let target=bytes(&mut vm,&pattern(40)).unwrap();
    let mut read_ty=vm.builtin_type("System.ReadOnlySpan`1");read_ty.generic_args=vec![TypeHandle::builtin(5)];
    let mut write_ty=vm.builtin_type("System.Span`1");write_ty.generic_args=vec![TypeHandle::builtin(5)];
    let key_span=vm.span_from_array(&read_ty,key,0,None).unwrap();
    let info_span=vm.span_from_array(&read_ty,info,0,None).unwrap();
    let destination=vm.span_from_array(&write_ty,target.clone(),0,None).unwrap();
    let method=fake(&mut vm,HKDF,"Expand",false);
    vm.config.max_steps=Some(100);
    limited(hkdf(&mut vm,&method,&[name,key_span,destination,info_span],
        &params(&[ALGORITHM_NAME,READ_SPAN,SPAN,READ_SPAN]),VOID));
    assert_eq!(vm.io_bytes(&target).unwrap(),pattern(40));
}

#[test]
fn missing_and_forged_static_signatures_reject_before_indexing() {
    let mut vm=Runtime::new();
    for (owner,name,returned) in [(RFC2898,"Pbkdf2",TypeSig::SzArray(Box::new(TypeSig::U1))),
        (HKDF,"Extract",TypeSig::I4),(HKDF,"Expand",TypeSig::Void),(HKDF,"DeriveKey",TypeSig::SzArray(Box::new(TypeSig::U1)))] {
        let mut method=fake(&mut vm,owner,name,false);method.signature.return_type=returned;
        let value=super::super::call(&mut vm,&method,&[]).unwrap();
        assert!(matches!(value,Err(Trap::Error(Error::Unsupported(_)))),"{value:?}");
    }
}
