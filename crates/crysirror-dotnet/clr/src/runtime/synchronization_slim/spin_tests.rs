//! Focused malformed-entry and parking/lifetime tests accompany the CLR corpus.
use super::*;

fn method(owner: TypeHandle, name: &str, params: Vec<TypeSig>, result: TypeSig) -> ExternalMethod {
    ExternalMethod {
        owner,
        name: name.into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
    }
}

fn boxed(runtime: &mut Runtime, ty: TypeHandle, value: Value) -> ObjectRef {
    runtime
        .heap
        .allocate(ObjectData::Boxed { ty, value })
        .unwrap()
}

#[test]
fn spin_default_values_have_independent_storage() {
    let mut runtime = Runtime::new();
    for name in ["System.Threading.SpinLock", "System.Threading.SpinWait"] {
        let ty = runtime.builtin_type(name);
        let first = runtime.spin_default(&ty).unwrap();
        let second = first.clone();
        assert_eq!(first, second);
        assert_eq!(runtime.value_type(&first).unwrap(), ty);
    }
}

#[test]
fn malformed_spin_signatures_fail_before_mutating_values_or_flags() {
    let mut runtime = Runtime::new();
    for (owner, name, params, result) in [
        (
            "System.Threading.SpinLock",
            "Enter",
            vec![TypeSig::ByRef(Box::new(TypeSig::Bool))],
            TypeSig::Void,
        ),
        (
            "System.Threading.SpinLock",
            "TryEnter",
            vec![TypeSig::I4, TypeSig::ByRef(Box::new(TypeSig::Bool))],
            TypeSig::Void,
        ),
        (
            "System.Threading.SpinWait",
            "SpinOnce",
            vec![TypeSig::I4],
            TypeSig::Void,
        ),
        (
            "System.Threading.SpinWait",
            "get_Count",
            vec![],
            TypeSig::I4,
        ),
    ] {
        let ty = runtime.builtin_type(owner);
        let value = runtime.spin_default(&ty).unwrap();
        let object = boxed(&mut runtime, ty.clone(), value.clone());
        let flag = boxed(&mut runtime, TypeHandle::builtin(2), Value::I32(1));
        let good = method(ty, name, params.clone(), result);
        let mut arguments = vec![Value::ByRef(ManagedByRef::Boxed(object))];
        for parameter in params {
            arguments.push(if matches!(parameter, TypeSig::ByRef(_)) {
                Value::ByRef(ManagedByRef::Boxed(flag))
            } else {
                Value::I32(0)
            });
        }
        for variation in 0..10 {
            let mut bad = good.clone();
            match variation {
                0 => bad.signature.has_this = false,
                1 => bad.signature.explicit_this = true,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.sentinel = Some(0),
                4 => bad.signature.generic_arity = 1,
                5 => bad.method_args.push(TypeHandle::builtin(8)),
                6 => bad.signature.return_type = TypeSig::String,
                7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                8 => bad.signature.params.push(TypeSig::I8),
                9 => bad.name = "NoSuchSpinMember".into(),
                _ => unreachable!(),
            }
            let roots = runtime.transient_roots.len();
            assert!(
                matches!(
                    runtime.spin_call(&bad, &arguments),
                    Some(Err(Trap::Error(Error::Unsupported(_))))
                ),
                "{owner}::{name} mutation={variation}"
            );
            assert_eq!(
                runtime.read_byref(&ManagedByRef::Boxed(object)).unwrap(),
                value
            );
            assert_eq!(
                runtime.read_byref(&ManagedByRef::Boxed(flag)).unwrap(),
                Value::I32(1)
            );
            assert_eq!(runtime.transient_roots.len(), roots);
        }
    }
}

#[test]
fn spin_counter_overflow_resumes_at_the_coreclr_yield_threshold() {
    let mut runtime = Runtime::new();
    let ty = runtime.builtin_type("System.Threading.SpinWait");
    let mut value = runtime.spin_default(&ty).unwrap();
    let Value::Struct(record) = &mut value else {
        panic!("value type expected")
    };
    // Directly reach the signed-counter boundary without two billion calls.
    // .NET 8.0.22 SpinWait.SpinOnceCore specifies MaxValue -> YieldThreshold.
    record
        .fields
        .insert(field(&ty, 0xf970_0202), Value::I32(i32::MAX));
    let object = boxed(&mut runtime, ty.clone(), value);
    let receiver = Value::ByRef(ManagedByRef::Boxed(object));
    let spin = method(ty.clone(), "SpinOnce", vec![TypeSig::I4], TypeSig::Void);
    runtime
        .spin_call(&spin, &[receiver.clone(), Value::I32(-1)])
        .unwrap()
        .unwrap();
    let count = method(ty, "get_Count", vec![], TypeSig::I4);
    assert_eq!(
        runtime.spin_call(&count, &[receiver]).unwrap().unwrap(),
        Some(Value::I32(10))
    );
}

#[test]
fn an_untracked_recursive_enter_waits_and_preserves_lock_taken_on_host_budget_failure() {
    let mut runtime = Runtime::with_config(RuntimeConfig {
        max_steps: Some(8),
        ..RuntimeConfig::default()
    });
    let ty = runtime.builtin_type("System.Threading.SpinLock");
    let value = runtime.spin_default(&ty).unwrap();
    let object = boxed(&mut runtime, ty.clone(), value);
    let first_flag = boxed(&mut runtime, TypeHandle::builtin(2), Value::I32(0));
    let second_flag = boxed(&mut runtime, TypeHandle::builtin(2), Value::I32(0));
    let receiver = Value::ByRef(ManagedByRef::Boxed(object));
    let first = Value::ByRef(ManagedByRef::Boxed(first_flag));
    let second = Value::ByRef(ManagedByRef::Boxed(second_flag));
    let ctor = method(ty.clone(), ".ctor", vec![TypeSig::Bool], TypeSig::Void);
    runtime
        .spin_call(&ctor, &[receiver.clone(), Value::I32(0)])
        .unwrap()
        .unwrap();
    let enter = method(
        ty.clone(),
        "Enter",
        vec![TypeSig::ByRef(Box::new(TypeSig::Bool))],
        TypeSig::Void,
    );
    runtime
        .spin_call(&enter, &[receiver.clone(), first])
        .unwrap()
        .unwrap();
    assert!(matches!(
        runtime.spin_call(&enter, &[receiver.clone(), second]),
        Some(Err(Trap::Error(Error::ResourceLimit(_))))
    ));
    assert_eq!(
        runtime
            .read_byref(&ManagedByRef::Boxed(second_flag))
            .unwrap(),
        Value::I32(0)
    );
    let held = method(ty.clone(), "get_IsHeld", vec![], TypeSig::Bool);
    assert_eq!(
        runtime
            .spin_call(&held, &[receiver.clone()])
            .unwrap()
            .unwrap(),
        Some(Value::I32(1))
    );
    let exit = method(ty, "Exit", vec![], TypeSig::Void);
    runtime.spin_call(&exit, &[receiver]).unwrap().unwrap();
    assert!(runtime.transient_roots.is_empty());
}

#[test]
fn classic_sync_entry_rejects_class_value_marker_swaps_before_initialization() {
    fn flip(signature: &mut TypeSig) -> bool {
        match signature {
            TypeSig::Class(token) => {
                *signature = TypeSig::ValueType(*token);
                true
            }
            TypeSig::ValueType(token) => {
                *signature = TypeSig::Class(*token);
                true
            }
            TypeSig::GenericInst { is_value_type, .. } => {
                *is_value_type = !*is_value_type;
                true
            }
            _ => false,
        }
    }
    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/SyncPrimitivesFixture.dll"
        ))
        .unwrap();
    let references = runtime.assembly(assembly).unwrap().member_refs.clone();
    let mut checked = 0;
    for reference in references {
        let Ok(CallTarget::External(good)) =
            runtime.resolve_method(assembly, reference.token, &[], &[])
        else {
            continue;
        };
        let Some(primitive) = kind(&runtime.base_type_name(&good.owner).unwrap()) else {
            continue;
        };
        let object = runtime.new_object(&good.owner).unwrap();
        let mut args = vec![Value::Object(object)];
        for signature in &good.signature.params {
            let ty = runtime.resolve_sig(assembly, signature, &[], &[]).unwrap();
            args.push(runtime.default_value(&ty).unwrap());
        }
        if runtime.sync_signature(&good, &args, primitive).is_none() {
            continue;
        }
        for position in 0..=good.signature.params.len() {
            let mut bad = good.clone();
            let signature = if position == bad.signature.params.len() {
                &mut bad.signature.return_type
            } else {
                &mut bad.signature.params[position]
            };
            if !flip(signature) {
                continue;
            }
            let before = match runtime.heap.get(object).unwrap() {
                ObjectData::Instance { fields, .. } => fields.clone(),
                _ => panic!("instance expected"),
            };
            assert!(
                matches!(
                    runtime.synchronization_slim_call(&bad, &args),
                    Some(Err(Trap::Error(Error::Unsupported(_))))
                ),
                "{} position={position}",
                bad.name
            );
            let after = match runtime.heap.get(object).unwrap() {
                ObjectData::Instance { fields, .. } => fields,
                _ => panic!("instance expected"),
            };
            assert_eq!(after, &before);
            checked += 1;
        }
    }
    assert!(
        checked >= 10,
        "expected timeout/token/policy/delegate/return-type marker coverage, got {checked}"
    );
    assert!(runtime.transient_roots.is_empty());
}
