use super::*;

fn exact(vm: &mut Runtime, offset: bool) -> ExternalMethod {
    let name=if offset{"System.DateTimeOffset"}else{"System.DateTime"};
    let owner=vm.builtin_type(name);let provider=vm.builtin_type("System.IFormatProvider");
    ExternalMethod {
        owner:owner.clone(),name:"ParseExact".into(),assembly:usize::MAX,
        method_args:vec![],method_token:None,
        signature:MethodSig {
            has_this:false,explicit_this:false,generic_arity:0,calling_convention:0,sentinel:None,
            params:vec![TypeSig::String,TypeSig::String,TypeSig::Class(provider.token)],
            return_type:TypeSig::ValueType(owner.token),
        }
    }
}

#[test]
fn date_text_signatures_reject_before_allocating_or_calling_provider() {
    let mut vm=Runtime::new();
    for offset in [false,true] {
        let e=exact(&mut vm,offset);
        for variant in 0..10 {
            let mut bad=e.clone();
            match variant {
                0=>bad.signature.has_this=true,
                1=>bad.signature.explicit_this=true,
                2=>bad.signature.generic_arity=1,
                3=>bad.signature.calling_convention=5,
                4=>bad.signature.sentinel=Some(0),
                5=>bad.signature.return_type=TypeSig::I4,
                6=>bad.method_args.push(TypeHandle::builtin(8)),
                7=>bad.owner.generic_args.push(TypeHandle::builtin(8)),
                8=>bad.signature.params[0]=TypeSig::Object,
                _=>{let TypeSig::Class(token)=bad.signature.params[2]else{unreachable!()};bad.signature.params[2]=TypeSig::ValueType(token);},
            }
            let before=vm.heap.stats().allocated_objects;let statics=vm.statics.clone();
            let result=vm.datetime_parse_call(&bad,&[Value::Null,Value::Null,Value::Null],offset);
            assert!(matches!(result,Err(Trap::Error(Error::Unsupported(_)))),"{offset}/{variant}: {result:?}");
            assert_eq!(before,vm.heap.stats().allocated_objects);
            assert_eq!(statics,vm.statics);assert!(vm.transient_roots.is_empty());
        }
    }
}

#[test]
fn date_static_parsing_requires_the_exact_self_type_and_slot() {
    let mut vm=Runtime::new();
    for offset in [false,true] {
        let actual=vm.builtin_type(if offset{"System.DateTimeOffset"}else{"System.DateTime"});
        let other=vm.builtin_type(if offset{"System.DateTime"}else{"System.DateTimeOffset"});
        let provider=vm.builtin_type("System.IFormatProvider");
        let mut owner=vm.builtin_type("System.IParsable`1");owner.generic_args.push(actual.clone());
        let e=ExternalMethod {owner,name:"Parse".into(),assembly:usize::MAX,method_args:vec![],method_token:None,
            signature:MethodSig {has_this:false,explicit_this:false,generic_arity:0,calling_convention:0,sentinel:None,
                params:vec![TypeSig::String,TypeSig::Class(provider.token)],return_type:TypeSig::Var(0)}};
        assert!(vm.datetime_static_target(&CallTarget::External(e.clone()),&actual).unwrap().is_some());
        assert!(vm.datetime_static_target(&CallTarget::External(e.clone()),&other).unwrap().is_none());
        let mut bad=e;bad.name="ParseExact".into();
        assert!(vm.datetime_static_target(&CallTarget::External(bad),&actual).unwrap().is_none());
    }
}

#[test]
fn date_input_work_is_bounded_and_releases_transient_roots() {
    let mut vm=Runtime::new();let e=exact(&mut vm,false);
    let input=Value::Object(vm.string(&"9".repeat(8192)).unwrap());
    let pattern=Value::Object(vm.string("yyyy-MM-dd").unwrap());
    let _input=vm.heap.root(input.as_object().unwrap()).unwrap();
    let _pattern=vm.heap.root(pattern.as_object().unwrap()).unwrap();
    vm.globalization_date_format(&Value::Null).unwrap();
    vm.config.max_steps=Some(128);vm.steps=0;
    let result=vm.datetime_parse_call(&e,&[input,pattern,Value::Null],false);
    assert!(matches!(result,Err(Trap::Error(Error::ResourceLimit(_)))),"{result:?}");
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn date_culture_patterns_are_admitted_before_alternative_staging() {
    let mut vm=Runtime::new();
    let mut info=format::DateFormat::invariant();
    info.short_date=vec![121;8192];
    vm.config.max_steps=Some(128);vm.steps=0;
    let result=vm.datetime_parse_general_text(&units("2024-02-29"),&info,0,false);
    assert!(matches!(result,Err(Trap::Error(Error::ResourceLimit(_)))),"{result:?}");
    assert_eq!(vm.heap.stats().allocated_objects,0);
}
