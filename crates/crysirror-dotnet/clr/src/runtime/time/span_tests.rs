use super::*;

fn method(vm:&mut Runtime)->ExternalMethod{
    let provider=vm.builtin_type("System.IFormatProvider");
    ExternalMethod{owner:vm.builtin_type("System.TimeSpan"),name:"ToString".into(),assembly:usize::MAX,
        method_args:vec![],method_token:None,signature:MethodSig{has_this:true,explicit_this:false,generic_arity:0,
            calling_convention:0,sentinel:None,params:vec![TypeSig::String,TypeSig::Class(provider.token)],return_type:TypeSig::String}}
}

#[test]
fn timespan_static_parsing_slot_checks_constraint_and_declared_signature(){
    let mut vm=Runtime::new();let time=vm.builtin_type("System.TimeSpan");let provider=vm.builtin_type("System.IFormatProvider");
    let mut owner=vm.builtin_type("System.IParsable`1");owner.generic_args.push(time.clone());
    let e=ExternalMethod{owner,name:"Parse".into(),assembly:usize::MAX,method_args:vec![],method_token:None,
        signature:MethodSig{has_this:false,explicit_this:false,generic_arity:0,calling_convention:0,sentinel:None,
            params:vec![TypeSig::String,TypeSig::Class(provider.token)],return_type:TypeSig::Var(0)}};
    let target=CallTarget::External(e.clone());
    assert!(vm.timespan_static_target(&target,&time).unwrap().is_some());
    let other=vm.builtin_type("System.DateTime");assert!(vm.timespan_static_target(&target,&other).unwrap().is_none());
    for variant in 0..9{
        let mut bad=e.clone();match variant{
            0=>bad.name="ParseExact".into(),1=>bad.signature.has_this=true,2=>bad.signature.explicit_this=true,
            3=>bad.signature.generic_arity=1,4=>bad.signature.return_type=TypeSig::Class(time.token),
            5=>bad.signature.params[1]=TypeSig::ValueType(provider.token),6=>{bad.signature.params.remove(1);},
            7=>bad.method_args.push(time.clone()),_=>bad.owner.generic_args.push(time.clone()),
        }
        let before=vm.heap.stats().allocated_objects;let statics=vm.statics.clone();
        assert!(vm.timespan_static_target(&CallTarget::External(bad),&time).unwrap().is_none(),"variant {variant}");
        assert_eq!(before,vm.heap.stats().allocated_objects);assert_eq!(statics,vm.statics);
    }
}

#[test]
fn timespan_text_rejects_malformed_signatures_before_heap_or_out_changes(){
    let mut vm=Runtime::new();let original=method(&mut vm);
    let value=vm.time_value("System.TimeSpan",123,0,0);
    for variant in 0..8{
        let mut bad=original.clone();match variant{
            0=>bad.signature.has_this=false,
            1=>bad.signature.explicit_this=true,
            2=>bad.signature.generic_arity=1,
            3=>bad.signature.calling_convention=5,
            4=>bad.signature.sentinel=Some(0),
            5=>bad.signature.return_type=TypeSig::I4,
            6=>bad.method_args.push(TypeHandle::builtin(8)),
            _=>{let TypeSig::Class(token)=bad.signature.params[1]else{unreachable!()};bad.signature.params[1]=TypeSig::ValueType(token);},
        }
        let before=vm.heap.stats().allocated_objects;let statics=vm.statics.clone();
        let result=vm.timespan_text_call(&bad,&[value.clone(),Value::Null,Value::Null]);
        assert!(matches!(result,Err(Trap::Error(Error::Unsupported(_)))),"variant {variant}: {result:?}");
        assert_eq!(before,vm.heap.stats().allocated_objects);assert_eq!(statics,vm.statics);
        assert!(vm.transient_roots.is_empty());
    }
}

#[test]
fn timespan_custom_output_checks_limits_before_managed_publication(){
    let mut vm=Runtime::new();let e=method(&mut vm);
    let value=vm.time_value("System.TimeSpan",i64::MAX,0,0);
    // The heap validates already-live strings when lowering a limit. Keep the
    // format input below that limit while expanding twenty 8-digit day fields
    // to a 160-code-unit result, so admission fails in the formatter itself.
    let pattern=Value::Object(vm.string(&"%d".repeat(20)).unwrap());
    let _root=vm.heap.root(pattern.as_object().unwrap()).unwrap();
    vm.globalization_timespan_decimal(&Value::Null).unwrap();
    let mut limits=vm.heap.resource_limits().clone();limits.max_string_code_units=Some(128);vm.heap.set_resource_limits(limits).unwrap();
    let before=vm.heap.stats().allocated_objects;
    let result=vm.timespan_text_call(&e,&[value.clone(),pattern,Value::Null]);
    assert!(matches!(result,Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(before,vm.heap.stats().allocated_objects);assert!(vm.transient_roots.is_empty());
    let Some(Value::Object(object))=vm.timespan_text_call(&e,&[value,Value::Null,Value::Null]).unwrap()else{panic!("missing recovery string")};
    assert_eq!(vm.get_string(object).unwrap(),"10675199.02:48:05.4775807");
}

#[test]
fn timespan_pattern_scan_is_bounded_before_provider_or_output(){
    let mut vm=Runtime::with_config(RuntimeConfig{max_steps:Some(64),..RuntimeConfig::default()});let e=method(&mut vm);
    let value=vm.time_value("System.TimeSpan",123,0,0);
    let pattern=Value::Object(vm.string(&format!("'{}'","x".repeat(4096))).unwrap());
    let before=vm.heap.stats().allocated_objects;let statics=vm.statics.clone();
    let result=vm.timespan_text_call(&e,&[value,pattern,Value::Null]);
    assert!(matches!(result,Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(before,vm.heap.stats().allocated_objects);assert_eq!(statics,vm.statics);assert!(vm.transient_roots.is_empty());
}
