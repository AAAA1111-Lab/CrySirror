use super::*;

fn method(vm:&mut Runtime,name:&str,params:Vec<TypeSig>,return_type:TypeSig)->ExternalMethod{
    ExternalMethod{owner:vm.builtin_type(NAME),name:name.into(),assembly:usize::MAX,method_args:vec![],method_token:None,
        signature:MethodSig{has_this:true,explicit_this:false,calling_convention:0,generic_arity:0,sentinel:None,params,return_type}}
}
fn fixture(vm:&mut Runtime)->usize{
    vm.load_assembly(include_bytes!("../../../../tests/fixtures/Dev32XmlSerializerFixture.dll")).unwrap()
}

#[test]
fn serializer_signature_rejects_wrong_return_before_state() {
    let mut vm=Runtime::new();
    let receiver=object(&mut vm,NAME,&[]).unwrap();
    let e=ExternalMethod{owner:vm.builtin_type(NAME),name:"Deserialize".into(),assembly:usize::MAX,
        method_args:vec![],method_token:None,signature:MethodSig{has_this:true,explicit_this:false,
        calling_convention:0,generic_arity:0,sentinel:None,params:vec![TypeSig::Object],return_type:TypeSig::String}};
    assert!(matches!(call(&mut vm,&e,&[receiver.clone(),Value::Null]),Err(Trap::Error(Error::Unsupported(_)))));
    assert_eq!(get(&vm,&receiver,TYPE).unwrap(),Value::Null);
}

#[test]
fn serializer_forged_writer_classification_cannot_mutate_state(){
    let mut vm=Runtime::new();
    let receiver=object(&mut vm,NAME,&[]).unwrap();
    let writer=object(&mut vm,WRITER_IMPL,&[(STATE,Value::I32(0))]).unwrap();
    let token=vm.builtin_type(WRITER).token;
    let e=method(&mut vm,"Serialize",vec![TypeSig::ValueType(token),TypeSig::Object],TypeSig::Void);
    assert!(matches!(super::super::call(&mut vm,&e,&[receiver,writer.clone(),Value::Null]),Some(Err(Trap::Error(Error::Unsupported(_))))));
    assert_eq!(int(&vm,&writer,STATE).unwrap(),0);
    assert_eq!(get(&vm,&writer,DATA).unwrap(),Value::Null);
}

#[test]
fn serializer_plan_failure_is_not_published_and_releases_roots(){
    let mut vm=Runtime::new();let module=fixture(&mut vm);
    let ty=vm.find_type(module,"XUnsupportedNested").unwrap();
    let type_value=Value::Object(vm.reflection_object(RuntimeToken::Type(ty)).unwrap());
    let receiver=object(&mut vm,NAME,&[]).unwrap();
    let type_token=vm.builtin_type("System.Type").token;
    let e=method(&mut vm,".ctor",vec![TypeSig::Class(type_token)],TypeSig::Void);
    let roots=vm.transient_roots.len();
    let result=super::super::call(&mut vm,&e,&[receiver.clone(),type_value]);
    assert!(matches!(result,Some(Err(Trap::Error(Error::Unsupported(ref text))))if text.ends_with("XmlTextAttribute")));
    assert_eq!(vm.transient_roots.len(),roots);
    assert_eq!(get(&vm,&receiver,TYPE).unwrap(),Value::Null);
}

#[test]
fn serializer_mapping_work_budget_precedes_state_publication(){
    let mut vm=Runtime::new();let module=fixture(&mut vm);
    let ty=vm.find_type(module,"XPlain").unwrap();
    let type_value=Value::Object(vm.reflection_object(RuntimeToken::Type(ty)).unwrap());
    let receiver=object(&mut vm,NAME,&[]).unwrap();
    let type_token=vm.builtin_type("System.Type").token;
    let e=method(&mut vm,".ctor",vec![TypeSig::Class(type_token)],TypeSig::Void);
    vm.config.max_steps=Some(vm.steps);
    let roots=vm.transient_roots.len();
    let result=super::super::call(&mut vm,&e,&[receiver.clone(),type_value]);
    assert!(matches!(result,Some(Err(Trap::Error(Error::ResourceLimit(_))))));
    assert_eq!(vm.transient_roots.len(),roots);
    assert_eq!(get(&vm,&receiver,TYPE).unwrap(),Value::Null);
}

#[test]
fn serializer_callbacks_and_wrapped_exceptions_release_transient_roots(){
    let mut vm=Runtime::with_config(RuntimeConfig{gc_stress:true,max_steps:Some(20_000_000),..Default::default()});
    let module=fixture(&mut vm);let roots=vm.transient_roots.len();
    for method in ["FreshGetterGc","FlatObjectGc","GetterExceptionIdentity","SetterExceptionIdentity","CtorExceptionIdentity","FinalFlushExceptionIdentity","ReaderExceptionIdentity"]{
        let result=vm.invoke_static(module,"Dev32XmlSerializerCases",method,&[]).unwrap();
        let Some(Value::Object(value))=result else{panic!("missing callback result")};
        assert!(!vm.get_string(value).unwrap().is_empty());
        assert_eq!(vm.transient_roots.len(),roots,"{method}");
        vm.collect_garbage().unwrap();
    }
}

#[test]
fn serializer_string_admission_precedes_utf16_conversion(){
    for payload_budget in [false,true]{
        let mut vm=Runtime::new();
        // Invalid UTF-16 makes conversion order observable: resource denial
        // must win before inspecting/copying this large scalar payload.
        let value=Value::Object(vm.string_utf16(vec![0xd800;100_000]).unwrap());
        let node=Node{ty:vm.builtin_type("System.String"),name:"string".into(),ns:String::new(),kind:Kind::Scalar};
        if payload_budget{
            let usage=vm.heap.resource_usage().unwrap();
            let mut limits=vm.resource_limits();
            limits.heap.max_live_payload_bytes=Some(usage.live_payload_bytes+8192);
            vm.set_resource_limits(limits).unwrap();
        }else{
            vm.config.max_steps=Some(vm.steps+1);
        }
        assert!(matches!(scalar::render(&mut vm,&node,&value),Err(Trap::Error(Error::ResourceLimit(_)))));
    }
}

#[test]
fn serializer_native_scope_denial_unwinds_all_counters_and_roots(){
    let mut vm=Runtime::with_config(RuntimeConfig{gc_stress:true,max_steps:Some(20_000_000),..Default::default()});
    let module=fixture(&mut vm);let roots=vm.transient_roots.len();
    for method in ["BudgetDeepMapping","BudgetReentrantSerializer"]{
        assert!(matches!(vm.invoke_static(module,"Dev32XmlSerializerCases",method,&[]),Err(Error::ResourceLimit(_))));
        assert_eq!(vm.transient_roots.len(),roots);
        let owner=vm.builtin_type(NAME);let key=field(&owner,SCOPE_DEPTH);
        assert!(vm.thread_statics.get(&vm.thread_id).and_then(|fields|fields.get(&key)).is_none());
        let Some(Value::Object(value))=vm.invoke_static(module,"Dev32XmlSerializerCases","RootPrimitive",&[]).unwrap()else{panic!("missing recovery")};
        assert_eq!(vm.get_string(value).unwrap(),"<int>-8</int>|42");
        vm.collect_garbage().unwrap();
    }
}
