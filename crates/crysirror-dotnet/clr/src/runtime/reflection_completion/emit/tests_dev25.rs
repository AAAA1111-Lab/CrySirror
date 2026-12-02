use super::*;

fn method(vm: &mut Runtime, returned: TypeHandle, parameters: Vec<TypeHandle>) -> Value {
    let mark = vm.transient_roots.len();
    let ty = vm.builtin_type(DYNAMIC);
    let method = Value::Object(vm.new_object(&ty).unwrap());
    vm.transient_roots.push(method.clone());
    let name = Value::Object(vm.string("host-generated").unwrap());
    let returned = Value::Object(vm.reflection_object(RuntimeToken::Type(returned)).unwrap());
    let mut arguments = Vec::new();
    for ty in parameters {
        arguments.push(Value::Object(
            vm.reflection_object(RuntimeToken::Type(ty)).unwrap(),
        ));
    }
    let arguments = vm.emit_array("System.Type", arguments).unwrap();
    let external = ExternalMethod {
        owner: ty,
        name: ".ctor".into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params: Vec::new(),
            return_type: TypeSig::Void,
        },
        assembly: usize::MAX,
        method_args: Vec::new(),
        method_token: None,
    };
    vm.emit_constructor(
        &external,
        &[method.clone(), name, returned, arguments],
        &["System.String", "System.Type", "System.Type[]"],
    )
    .unwrap();
    vm.transient_roots.truncate(mark);
    method
}

fn emit(vm: &mut Runtime, method: &Value, opcode: u16, operand: Value, flag: i32, width: usize) {
    vm.emit_append_instruction(method, by_code(opcode).unwrap(), operand, flag, width)
        .unwrap();
}

fn func(vm: &mut Runtime, returned: TypeHandle) -> Value {
    let mut ty = vm.builtin_type("System.Func`1");
    ty.generic_args.push(returned);
    Value::Object(vm.reflection_object(RuntimeToken::Type(ty)).unwrap())
}

#[test]
fn emitted_loops_and_recursive_calls_obey_budget_and_restore_runtime_roots() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_steps: Some(60),
        max_frames: 12,
        ..RuntimeConfig::default()
    });
    let infinite = method(&mut vm, TypeHandle::builtin(1), Vec::new());
    let root = vm.root(infinite.as_object().unwrap()).unwrap();
    let label = vm.emit_define_label(&infinite).unwrap();
    vm.emit_mark_label(&infinite, &label).unwrap();
    emit(&mut vm, &infinite, 0x38, label, 1, 4);
    let mark = vm.transient_roots.len();
    assert!(matches!(
        vm.emit_execute(&infinite, &[]),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.transient_roots.len(), mark);
    assert!(vm.thread_statics.values().all(HashMap::is_empty));
    drop(root);
    vm.steps = 0;
    let recursive = method(&mut vm, TypeHandle::builtin(1), Vec::new());
    let root = vm.root(recursive.as_object().unwrap()).unwrap();
    emit(&mut vm, &recursive, 0x28, recursive.clone(), 0, 4);
    emit(&mut vm, &recursive, 0x2a, Value::Null, 0, 0);
    vm.config.max_steps = None;
    assert!(matches!(
        vm.emit_execute(&recursive, &[]),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.transient_roots.len(), mark);
    assert!(vm.thread_statics.values().all(HashMap::is_empty));
    drop(root);
}

#[test]
fn emitted_delegate_keeps_graph_and_closed_target_alive_without_permanent_cache_roots() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let dynamic = method(
        &mut vm,
        TypeHandle::builtin(8),
        vec![TypeHandle::builtin(28)],
    );
    let method_root = vm.root(dynamic.as_object().unwrap()).unwrap();
    emit(&mut vm, &dynamic, 0x1d, Value::Null, 0, 0);
    emit(&mut vm, &dynamic, 0x2a, Value::Null, 0, 0);
    let target = Value::Object(vm.new_object(&TypeHandle::builtin(28)).unwrap());
    let delegate_type = func(&mut vm, TypeHandle::builtin(8));
    let mark = vm.transient_roots.len();
    let delegate = vm
        .emit_create_delegate(&dynamic, &delegate_type, target.clone())
        .unwrap();
    let delegate_root = vm.root(delegate.as_object().unwrap()).unwrap();
    vm.transient_roots.truncate(mark);
    drop(method_root);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(dynamic.as_object().unwrap()).is_ok());
    assert!(vm.heap.get(target.as_object().unwrap()).is_ok());
    let ObjectData::Delegate { invocations, .. } =
        vm.heap.get(delegate.as_object().unwrap()).unwrap().clone()
    else {
        panic!("delegate storage")
    };
    let (call, args) = vm.reflection_delegate_target(&invocations[0], &[]).unwrap();
    assert_eq!(vm.invoke_target(call, args).unwrap(), Some(Value::I32(7)));
    drop(delegate_root);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(dynamic.as_object().unwrap()).is_err());
    assert!(vm.heap.get(target.as_object().unwrap()).is_err());
}

#[test]
fn forged_emitted_delegate_descriptor_is_rejected_before_body_execution() {
    let mut vm = Runtime::new();
    let dynamic = method(&mut vm, TypeHandle::builtin(8), Vec::new());
    emit(&mut vm, &dynamic, 0x17, Value::Null, 0, 0);
    emit(&mut vm, &dynamic, 0x2a, Value::Null, 0, 0);
    let delegate_type = func(&mut vm, TypeHandle::builtin(8));
    let mark = vm.transient_roots.len();
    let delegate = vm
        .emit_create_delegate(&dynamic, &delegate_type, Value::Null)
        .unwrap();
    vm.transient_roots.truncate(mark);
    let ObjectData::Delegate { invocations, .. } =
        vm.heap.get(delegate.as_object().unwrap()).unwrap().clone()
    else {
        panic!("delegate storage")
    };
    let (CallTarget::External(original), args) =
        vm.reflection_delegate_target(&invocations[0], &[]).unwrap()
    else {
        panic!("private generated call")
    };
    for mutation in 0..4 {
        let mut external = original.clone();
        match mutation {
            0 => external.signature.has_this = false,
            1 => external.signature.generic_arity = 1,
            2 => external.method_args[0] = TypeHandle::builtin(9),
            _ => external.signature.return_type = TypeSig::MVar(17),
        }
        let before = vm.heap.stats();
        let result = vm.emitted_call(&external, &args).unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(vm.heap.stats(), before);
        assert_eq!(vm.transient_roots.len(), mark);
    }
}

#[test]
fn opcode_field_rejects_a_class_marker_before_publishing_the_value() {
    let image = include_bytes!("../../../../tests/fixtures/DynamicMethodsDev25Fixture.dll");
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(image).unwrap();
    let reference = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .find(|row| row.name == "Ldarg" && matches!(row.signature, MemberRefSig::Field(_)))
        .unwrap()
        .clone();
    let MemberRefSig::Field(TypeSig::ValueType(token)) = reference.signature else {
        panic!("real CLR emitted OpCode marker")
    };
    Arc::make_mut(&mut vm.assemblies[assembly]).member_refs
        [(reference.token & 0xffffff) as usize - 1]
        .signature = MemberRefSig::Field(TypeSig::Class(token));
    let before = vm.heap.stats();
    let statics = vm.statics.clone();
    assert!(matches!(
        vm.resolve_field(assembly, reference.token, &[], &[]),
        Err(Error::MissingField(_))
    ));
    assert_eq!(vm.heap.stats(), before);
    assert_eq!(vm.statics, statics);
}

#[test]
fn scalar_indirect_store_rejects_incompatible_storage_without_mutation() {
    let mut vm = Runtime::new();
    let double = TypeHandle::builtin(13);
    let reference = vm
        .compound_type(double.clone(), CompoundTypeKind::ByRef)
        .unwrap();
    let dynamic = method(&mut vm, TypeHandle::builtin(1), vec![reference]);
    emit(&mut vm, &dynamic, 0x02, Value::Null, 0, 0);
    emit(&mut vm, &dynamic, 0x23, Value::F64(9.0), 0, 8);
    emit(&mut vm, &dynamic, 0x54, Value::Null, 0, 0);
    emit(&mut vm, &dynamic, 0x2a, Value::Null, 0, 0);
    let cell = vm.make_array(double, vec![Value::F64(3.5)]).unwrap();
    let reference = ManagedByRef::ArrayElement {
        array: cell,
        index: 0,
    };
    let result = vm.emit_execute(&dynamic, &[Value::ByRef(reference.clone())]);
    assert!(
        matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
        "{result:?}"
    );
    assert_eq!(vm.read_byref(&reference).unwrap(), Value::F64(3.5));
}
