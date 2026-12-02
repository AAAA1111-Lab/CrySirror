use super::*;
use crate::resource_limits::HeapResourceLimits;

const GOLD: &str=include_str!("../../../validation/dev26r/hash-recovery-reference/vectors.tsv");
fn gold(name:&str)->Vec<u8> {
    let value=GOLD.lines().find_map(|line|line.strip_prefix(&format!("{name}\t"))).expect("independent reference exists");
    value.as_bytes().chunks_exact(2).map(|pair| {
        let d=|b:u8|if b<=b'9' {b-b'0'} else {b-b'a'+10};d(pair[0])*16+d(pair[1])
    }).collect()
}
fn object(vm:&mut Runtime,name:&str,algorithm:Algorithm,key:Option<&[u8]>,input:&[u8])->Value {
    let value=new(vm,name,&[]).unwrap();setup(vm,&value,algorithm,key).unwrap();
    provider_core(vm,&value,input).unwrap();value
}
fn method(vm:&mut Runtime,owner:&str,name:&str)->ExternalMethod {
    ExternalMethod {owner:vm.builtin_type(owner),name:name.into(),assembly:usize::MAX,
        method_args:vec![],method_token:None,signature:MethodSig {has_this:true,explicit_this:false,
            generic_arity:0,calling_convention:0,sentinel:None,params:vec![],return_type:TypeSig::Void}}
}
fn limited<T:std::fmt::Debug>(result:VmResult<T>) {
    assert!(matches!(result,Err(Trap::Error(Error::ResourceLimit(_)))),"{result:?}");
}
fn admit(vm:&mut Runtime,extra:usize) {
    let count=vm.heap.resource_usage().unwrap().live_objects;
    vm.heap.set_resource_limits(HeapResourceLimits {max_live_objects:Some(count+extra),..Default::default()}).unwrap();
}
fn relax(vm:&mut Runtime) {vm.heap.set_resource_limits(Default::default()).unwrap();vm.config.max_steps=None;}
fn state(vm:&Runtime,value:&Value)->Vec<u8> {vm.io_bytes(&get(vm,value,STATE).unwrap()).unwrap()}
fn current(vm:&Runtime,value:&Value)->Vec<u8> {State::read(vm,value).unwrap().finish().unwrap()}
fn returned(vm:&Runtime,value:Option<Value>)->Vec<u8> {vm.io_bytes(&value.unwrap()).unwrap()}

#[test]
fn incremental_reset_second_allocation_failure_retains_pending_hash() {
    let mut vm=Runtime::new();let receiver=object(&mut vm,INCREMENTAL,Algorithm::Sha256,None,b"abc");
    let method=method(&mut vm,INCREMENTAL,"GetHashAndReset");let before=state(&vm,&receiver);
    admit(&mut vm,1);
    limited(incremental(&mut vm,&method,&[receiver.clone()],&[],BYTE_ARRAY));
    assert_eq!(state(&vm,&receiver),before);
    assert_eq!(current(&vm,&receiver),gold("sha256_abc"));
    relax(&mut vm);
    let value=incremental(&mut vm,&method,&[receiver.clone()],&[],BYTE_ARRAY).unwrap();
    assert_eq!(returned(&vm,value),gold("sha256_abc"));
    assert_eq!(current(&vm,&receiver),gold("sha256_empty"));
}

#[test]
fn provider_hash_final_allocation_and_work_failures_retain_input() {
    let mut vm=Runtime::new();let receiver=object(&mut vm,"System.Security.Cryptography.SHA256Managed",Algorithm::Sha256,None,b"abc");
    let before=state(&vm,&receiver);admit(&mut vm,1);
    limited(provider_final(&mut vm,&receiver));
    assert_eq!(state(&vm,&receiver),before);
    relax(&mut vm);vm.config.max_steps=Some(vm.steps);
    limited(provider_final(&mut vm,&receiver));
    assert_eq!(state(&vm,&receiver),before);
    relax(&mut vm);
    let value=provider_final(&mut vm,&receiver).unwrap();
    assert_eq!(vm.io_bytes(&value).unwrap(),gold("sha256_abc"));
    assert_eq!(current(&vm,&receiver),gold("sha256_empty"));
}

#[test]
fn compute_hash_final_copy_failure_keeps_pending_input() {
    // final_virtual is ComputeHash's capture/clone/reinitialize stage. Input
    // already accepted by HashCore remains accepted after allocation rejection.
    for extra in 0..=2 {
        let mut vm=Runtime::new();let receiver=object(&mut vm,"System.Security.Cryptography.SHA256Managed",Algorithm::Sha256,None,b"prefixabc");
        let before=state(&vm,&receiver);admit(&mut vm,extra);
        limited(final_virtual(&mut vm,&receiver));
        assert_eq!(state(&vm,&receiver),before,"state changed after allowing {extra} final-stage allocations");
        assert_eq!(current(&vm,&receiver),gold("sha256_prefixabc"));
        relax(&mut vm);
        let value=final_virtual(&mut vm,&receiver).unwrap();
        assert_eq!(vm.io_bytes(&value).unwrap(),gold("sha256_prefixabc"));
    }
}

#[test]
fn shake_reset_allocation_and_work_rejections_preserve_state() {
    let mut vm=Runtime::new();let receiver=object(&mut vm,"System.Security.Cryptography.Shake128",Algorithm::Shake128,None,b"abc");
    let method=method(&mut vm,"System.Security.Cryptography.Shake128","GetHashAndReset");
    let before=state(&vm,&receiver);let args=[receiver.clone(),Value::I32(257)];let params=vec![INT.to_string()];
    admit(&mut vm,1);
    limited(shake(&mut vm,&method,&args,&params,BYTE_ARRAY,Algorithm::Shake128));
    assert_eq!(state(&vm,&receiver),before);
    relax(&mut vm);vm.config.max_steps=Some(vm.steps);
    limited(shake(&mut vm,&method,&args,&params,BYTE_ARRAY,Algorithm::Shake128));
    assert_eq!(state(&vm,&receiver),before);
    relax(&mut vm);
    let value=shake(&mut vm,&method,&args,&params,BYTE_ARRAY,Algorithm::Shake128).unwrap();
    assert_eq!(returned(&vm,value),gold("shake128_abc_257"));
    let value=shake(&mut vm,&method,&args,&params,BYTE_ARRAY,Algorithm::Shake128).unwrap();
    assert_eq!(returned(&vm,value),gold("shake128_empty_257"));
}

fn mac_snapshot(vm:&Runtime,receiver:&Value)->(Vec<u8>,Vec<u8>,Vec<u8>,i32,i32,i32) {
    (state(vm,receiver),vm.io_bytes(&get(vm,receiver,KEY).unwrap()).unwrap(),
     vm.io_bytes(&get(vm,receiver,HASH_VALUE).unwrap()).unwrap(),number(vm,receiver,ACTIVE).unwrap(),
     number(vm,receiver,HASH_SIZE).unwrap(),number(vm,receiver,BLOCK_SIZE).unwrap())
}
#[test]
fn hmac_key_setter_allocation_and_work_failures_preserve_provider_and_fields() {
    let mut vm=Runtime::new();let family="System.Security.Cryptography.HMACSHA256";
    let receiver=object(&mut vm,family,Algorithm::Sha256,Some(b"key"),b"abc");
    let cache=bytes(&mut vm,&[9,8,7]).unwrap();put(&mut vm,&receiver,&[(HASH_VALUE,cache),(ACTIVE,Value::I32(1))]).unwrap();
    let method=method(&mut vm,family,"set_Key");let key=bytes(&mut vm,b"next-key").unwrap();let args=[receiver.clone(),key];let p=vec![BYTE_ARRAY.to_string()];
    let before=mac_snapshot(&vm,&receiver);admit(&mut vm,1);
    limited(call(&mut vm,&method,&args,&p,VOID,family));
    assert_eq!(mac_snapshot(&vm,&receiver),before);
    relax(&mut vm);vm.config.max_steps=Some(vm.steps);
    limited(call(&mut vm,&method,&args,&p,VOID,family));
    assert_eq!(mac_snapshot(&vm,&receiver),before);
    relax(&mut vm);assert_eq!(current(&vm,&receiver),gold("hmac_key_abc"));
}

#[test]
fn concrete_hmac_key_setter_preserves_clr_protected_fields() {
    // Independently observed on CoreCLR 8.0.22 in ContractProbe.cs, rather than
    // inferred from the VM or from its private serialization.
    let mut vm=Runtime::new();let family="System.Security.Cryptography.HMACSHA256";
    let receiver=object(&mut vm,family,Algorithm::Sha256,Some(b"key"),b"abc");
    let cache=bytes(&mut vm,&gold("hmac_key_abc")).unwrap();put(&mut vm,&receiver,&[(HASH_VALUE,cache.clone())]).unwrap();
    let method=method(&mut vm,family,"set_Key");let key=bytes(&mut vm,b"next-key").unwrap();let args=[receiver.clone(),key];let p=vec![BYTE_ARRAY.to_string()];
    call(&mut vm,&method,&args,&p,VOID,family).unwrap();
    let current_cache=get(&vm,&receiver,HASH_VALUE).unwrap();
    assert!(matches!(current_cache,Value::Object(_)),"Key assignment discarded the completed Hash cache: {current_cache:?}");
    assert_eq!(vm.io_bytes(&current_cache).unwrap(),gold("hmac_key_abc"));
    put(&mut vm,&receiver,&[(ACTIVE,Value::I32(7)),(HASH_SIZE,Value::I32(123)),(BLOCK_SIZE,Value::I32(77))]).unwrap();
    call(&mut vm,&method,&args,&p,VOID,family).unwrap();
    assert_eq!(number(&vm,&receiver,ACTIVE).unwrap(),7);
    assert_eq!(number(&vm,&receiver,HASH_SIZE).unwrap(),123);
    assert_eq!(number(&vm,&receiver,BLOCK_SIZE).unwrap(),77);
    assert_eq!(current(&vm,&receiver),gold("hmac_next_key_empty"));
}

#[test]
fn independent_clr_base_hmac_disposal_and_provider_size_contracts() {
    const ASSEMBLY:&[u8]=include_bytes!("../../../validation/dev26r/hash-recovery-reference/ContractProbe03.dll");
    const EXPECTED:&str=include_str!("../../../validation/dev26r/hash-recovery-reference/ContractProbe03.expected.txt");
    for stress in [false,true] {
        let mut vm=Runtime::with_config(RuntimeConfig {gc_stress:stress,max_steps:Some(1_000_000),..Default::default()});
        let assembly=vm.load_assembly(ASSEMBLY).unwrap();
        let result=vm.invoke_static(assembly,"ContractProbe03","Run",&[]);
        assert!(result.is_ok(),"{result:?}; observed before failure: {}",vm.output());
        // Main prints the independent CLR identity, then invokes this exact
        // Run method. Compare every behavioral output line from that method.
        let actual=vm.output().to_string();
        assert_eq!(actual,EXPECTED,"gc_stress={stress}");
    }
}

#[test]
fn disposal_work_rejection_does_not_clear_key_or_provider() {
    let mut vm=Runtime::new();let receiver=object(&mut vm,"System.Security.Cryptography.HMACSHA256",Algorithm::Sha256,Some(b"key"),b"abc");
    let cache=bytes(&mut vm,&[9,8,7]).unwrap();put(&mut vm,&receiver,&[(HASH_VALUE,cache)]).unwrap();
    let before=mac_snapshot(&vm,&receiver);vm.config.max_steps=Some(vm.steps);
    limited(dispose(&mut vm,&receiver,true));
    assert_eq!(mac_snapshot(&vm,&receiver),before);
    assert_eq!(number(&vm,&receiver,DISPOSED).unwrap(),0);
    relax(&mut vm);dispose(&mut vm,&receiver,true).unwrap();
    assert!(matches!(get(&vm,&receiver,STATE).unwrap(),Value::Null));
    assert!(matches!(get(&vm,&receiver,KEY).unwrap(),Value::Null));
    assert_eq!(vm.io_bytes(&get(&vm,&receiver,HASH_VALUE).unwrap()).unwrap(),[9,8,7]);
}

#[test]
fn independent_clr_transform_block_validation_callbacks_and_overlap() {
    const ASSEMBLY:&[u8]=include_bytes!("../../../validation/dev26r/hash-recovery-reference/ContractProbe04.dll");
    const EXPECTED:&str=include_str!("../../../validation/dev26r/hash-recovery-reference/ContractProbe04.expected.txt");
    for stress in [false,true] {
        let mut vm=Runtime::with_config(RuntimeConfig {gc_stress:stress,max_steps:Some(1_000_000),..Default::default()});
        let assembly=vm.load_assembly(ASSEMBLY).unwrap();
        let result=vm.invoke_static(assembly,"ContractProbe04","Run",&[]);
        assert!(result.is_ok(),"{result:?}; observed before failure: {}",vm.output());
        assert_eq!(vm.output(),EXPECTED,"gc_stress={stress}");
    }
}
