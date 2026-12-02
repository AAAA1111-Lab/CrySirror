use super::*;
use crate::resource_limits::HeapResourceLimits;

fn method(vm: &mut Runtime, owner: &str, name: &str, params: Vec<TypeSig>, returned: TypeSig) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(owner), name: name.into(), assembly: usize::MAX,
        method_args: vec![], method_token: None,
        signature: MethodSig { has_this: true, explicit_this: false, generic_arity: 0,
            calling_convention: 0, sentinel: None, params, return_type: returned },
    }
}

fn memory(vm: &mut Runtime) -> ObjectRef {
    let ty = vm.builtin_type("System.IO.MemoryStream");
    let object = vm.new_object(&ty).unwrap();
    let ctor = method(vm, "System.IO.MemoryStream", ".ctor", vec![], TypeSig::Void);
    vm.io_call(&ctor, &[Value::Object(object)]).unwrap().unwrap();
    object
}

fn text(vm: &mut Runtime, stream: ObjectRef, writing: bool) -> ObjectRef {
    let owner = if writing { "System.IO.StreamWriter" } else { "System.IO.StreamReader" };
    let ty = vm.builtin_type(owner);
    let object = vm.new_object(&ty).unwrap();
    let stream_ty = vm.builtin_type("System.IO.Stream");
    let ctor = method(vm, owner, ".ctor", vec![TypeSig::Class(stream_ty.token)], TypeSig::Void);
    vm.io_call(&ctor, &[Value::Object(object), Value::Object(stream)]).unwrap().unwrap();
    object
}

#[test]
fn dev32_text_endpoint_invalid_counts_are_rejected() {
    for method in ["NegativeReadCount", "OversizedReadCount"] {
        let mut vm = Runtime::new();
        let assembly = vm.load_assembly(include_bytes!("../../../tests/fixtures/TextStreamsDev32.dll")).unwrap();
        let result = vm.invoke_static(assembly, "Dev32TextStreams.Cases", method, &[]);
        assert!(matches!(result, Err(Error::Managed { ref type_name, .. }) if type_name == "System.IO.IOException"), "{method}: {result:?}");
    }
}

#[test]
fn dev32_text_signature_validation_precedes_allocation_and_stream_callbacks() {
    for writing in [false, true] {
        let mut vm = Runtime::new();
        let owner = if writing { "System.IO.StreamWriter" } else { "System.IO.StreamReader" };
        let ty = vm.builtin_type(owner);
        let object = vm.new_object(&ty).unwrap();
        let stream = memory(&mut vm);
        let stream_ty = vm.builtin_type("System.IO.Stream");
        let good = method(&mut vm, owner, ".ctor", vec![TypeSig::Class(stream_ty.token)], TypeSig::Void);
        let args = [Value::Object(object), Value::Object(stream)];
        for mode in 0..10 {
            let mut bad = good.clone();
            match mode {
                0 => bad.signature.return_type = TypeSig::Object,
                1 => bad.signature.params[0] = TypeSig::I4,
                2 => bad.signature.has_this = false,
                3 => bad.signature.explicit_this = true,
                4 => bad.signature.generic_arity = 1,
                5 => bad.signature.calling_convention = 5,
                6 => bad.signature.sentinel = Some(0),
                7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                8 => bad.method_args.push(TypeHandle::builtin(8)),
                _ => bad.owner = vm.builtin_type(if writing { "System.IO.StreamReader" } else { "System.IO.StreamWriter" }),
            }
            let before = vm.heap.stats().allocated_objects;
            let roots = vm.transient_roots.len();
            let result = vm.io_text_call(&bad, &args, object, writing);
            assert!(matches!(result, Err(Trap::Error(Error::Unsupported(_)))), "writing={writing} mode={mode}: {result:?}");
            assert_eq!(vm.heap.stats().allocated_objects, before);
            assert_eq!(vm.transient_roots.len(), roots);
            assert!(vm.io_field(object, BUFFER).is_err(), "malformed constructor published state");
            assert!(vm.io_memory_state(stream).unwrap().open);
        }
        assert!(matches!(vm.io_call(&good, &[]), Some(Err(Trap::Error(Error::Unsupported(_))))));
    }
}

#[test]
fn dev32_text_guest_memberref_cannot_claim_private_resolved_bridge() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(include_bytes!("../../../tests/fixtures/TextStreamsDev32.dll")).unwrap();
    let stream = memory(&mut vm);
    let object = text(&mut vm, stream, true);
    let mut fake = method(&mut vm, "System.IO.StreamWriter", "Write", vec![TypeSig::MVar(0)], TypeSig::MVar(1));
    fake.assembly = assembly;
    fake.method_args = vec![TypeHandle::builtin(14), TypeHandle::builtin(1)];
    let value = Value::Object(vm.string("rejected").unwrap());
    let result = vm.io_call(&fake, &[Value::Object(object), value]);
    assert!(matches!(result, Some(Err(Trap::Error(Error::Unsupported(_))))));
    assert_eq!(vm.io_memory_state(stream).unwrap().length, 0);
}

#[test]
fn dev32_text_ctor_respects_heap_buffer_limits_and_cleans_roots() {
    for method in ["LargeReaderBuffer", "LargeWriterBuffer"] {
        let mut vm = Runtime::new();
        let assembly = vm.load_assembly(include_bytes!("../../../tests/fixtures/TextStreamsDev32.dll")).unwrap();
        vm.heap.set_resource_limits(HeapResourceLimits { max_array_elements: Some(256), ..Default::default() }).unwrap();
        let roots = vm.transient_roots.len();
        let result = vm.invoke_static(assembly, "Dev32TextStreams.Cases", method, &[]);
        assert!(matches!(result, Err(Error::ResourceLimit(_))), "{method}: {result:?}");
        assert_eq!(vm.transient_roots.len(), roots);
        vm.heap.set_resource_limits(Default::default()).unwrap();
        vm.collect_garbage().unwrap();
    }
}

#[test]
fn dev32_text_flush_work_budget_preserves_unencoded_characters() {
    let mut vm = Runtime::new();
    let stream = memory(&mut vm);
    let _stream = vm.heap.root(stream).unwrap();
    let writer = text(&mut vm, stream, true);
    let _writer = vm.heap.root(writer).unwrap();
    let write = method(&mut vm, "System.IO.StreamWriter", "Write", vec![TypeSig::String], TypeSig::Void);
    let input = Value::Object(vm.string("A").unwrap());
    vm.io_call(&write, &[Value::Object(writer), input]).unwrap().unwrap();
    let flush = method(&mut vm, "System.IO.StreamWriter", "Flush", vec![], TypeSig::Void);
    vm.config.max_steps = Some(vm.steps);
    let roots = vm.transient_roots.len();
    assert!(matches!(vm.io_call(&flush, &[Value::Object(writer)]), Some(Err(Trap::Error(Error::ResourceLimit(_))))));
    assert_eq!(vm.transient_roots.len(), roots);
    assert_eq!(vm.io_memory_state(stream).unwrap().length, 0);
    vm.config.max_steps = None;
    vm.collect_garbage().unwrap();
    vm.io_call(&flush, &[Value::Object(writer)]).unwrap().unwrap();
    assert_eq!(vm.io_memory_state(stream).unwrap().length, 1);
}

#[test]
fn dev32_text_exact_encoded_array_budget_accepts_ascii_without_worst_case_overcharge() {
    let mut vm = Runtime::new();
    let stream = memory(&mut vm);
    let _stream = vm.heap.root(stream).unwrap();
    let mut state = vm.io_memory_state(stream).unwrap();
    state.buffer = vm.io_byte_array(vec![0; 128]).unwrap();
    state.capacity = 128;
    state.expandable = false;
    vm.io_save_memory(stream, &state).unwrap();
    vm.heap.set_resource_limits(HeapResourceLimits { max_array_elements: Some(128), ..Default::default() }).unwrap();
    let ty = vm.builtin_type("System.IO.StreamWriter");
    let writer = vm.new_object(&ty).unwrap();
    let _writer = vm.heap.root(writer).unwrap();
    let stream_ty = vm.builtin_type("System.IO.Stream");
    let encoding_ty = vm.builtin_type("System.Text.Encoding");
    let ctor = method(&mut vm, "System.IO.StreamWriter", ".ctor", vec![
        TypeSig::Class(stream_ty.token), TypeSig::Class(encoding_ty.token), TypeSig::I4, TypeSig::Bool,
    ], TypeSig::Void);
    vm.io_call(&ctor, &[Value::Object(writer), Value::Object(stream), Value::Null, Value::I32(128), Value::I32(1)]).unwrap().unwrap();
    let write = method(&mut vm, "System.IO.StreamWriter", "Write", vec![TypeSig::String], TypeSig::Void);
    let input = Value::Object(vm.string(&"A".repeat(128)).unwrap());
    vm.io_call(&write, &[Value::Object(writer), input]).unwrap().unwrap();
    let flush = method(&mut vm, "System.IO.StreamWriter", "Flush", vec![], TypeSig::Void);
    vm.io_call(&flush, &[Value::Object(writer)]).unwrap().unwrap();
    assert_eq!(vm.io_memory_state(stream).unwrap().length, 128);
}
