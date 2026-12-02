use super::*;

const IMAGE: &[u8] =
    include_bytes!("../../../tests/fixtures/assembly_resources/AssemblyResourcesFixture.dll");
const CYCLE_A: &[u8] =
    include_bytes!("../../../tests/fixtures/assembly_resources/AssemblyResourceCycleA.dll");
const CYCLE_B: &[u8] =
    include_bytes!("../../../tests/fixtures/assembly_resources/AssemblyResourceCycleB.dll");

fn method(
    vm: &mut Runtime,
    assembly: usize,
    owner: &str,
    name: &str,
    params: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(owner),
        name: name.into(),
        assembly,
        method_args: vec![],
        method_token: None,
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
fn class(vm: &Runtime, assembly: usize, name: &str) -> TypeSig {
    let image = vm.assembly(assembly).unwrap();
    let entry = image
        .type_refs
        .iter()
        .find(|r| image.type_name(r.token).unwrap() == name)
        .unwrap();
    TypeSig::Class(entry.token)
}
fn malformed(method: &ExternalMethod) -> Vec<ExternalMethod> {
    let mut variants = Vec::new();
    let mut bad = method.clone();
    bad.signature.return_type = if bad.signature.return_type == TypeSig::Void {
        TypeSig::Bool
    } else {
        TypeSig::Void
    };
    variants.push(bad);
    if !method.signature.params.is_empty() {
        let mut bad = method.clone();
        bad.signature.params[0] = if bad.signature.params[0] == TypeSig::String {
            TypeSig::I4
        } else {
            TypeSig::String
        };
        variants.push(bad);
    }
    let mut bad = method.clone();
    bad.signature.has_this = !bad.signature.has_this;
    variants.push(bad);
    let mut bad = method.clone();
    bad.signature.explicit_this = true;
    variants.push(bad);
    let mut bad = method.clone();
    bad.signature.calling_convention = 5;
    variants.push(bad);
    let mut bad = method.clone();
    bad.signature.sentinel = Some(0);
    variants.push(bad);
    let mut bad = method.clone();
    bad.signature.generic_arity = 1;
    variants.push(bad);
    let mut bad = method.clone();
    bad.method_args.push(TypeHandle::builtin(8));
    variants.push(bad);
    let mut bad = method.clone();
    bad.owner.generic_args.push(TypeHandle::builtin(8));
    variants.push(bad);
    variants
}
fn open(vm: &mut Runtime, assembly: usize) -> Value {
    let name = "binary".encode_utf16().collect::<Vec<_>>();
    let resource = vm
        .resolve_manifest_resource(assembly, &name)
        .unwrap()
        .unwrap();
    vm.resource_stream_object(resource).unwrap()
}

#[test]
fn assembly_resource_signatures_reject_before_allocation_or_mutation() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(IMAGE).unwrap();
    let reflected = vm.resource_assembly_object(assembly).unwrap();
    let stream = open(&mut vm, assembly);
    let object = stream.as_object().unwrap();
    let info_type = vm.builtin_type("System.Reflection.ManifestResourceInfo");
    let descriptor = vm.new_object(&info_type).unwrap();
    let name = Value::Object(vm.string("binary").unwrap());
    let assembly_sig = class(&vm, assembly, "System.Reflection.Assembly");
    let info_sig = class(&vm, assembly, "System.Reflection.ManifestResourceInfo");
    let location = match class(&vm, assembly, "System.Reflection.ResourceLocation") {
        TypeSig::Class(token) => TypeSig::ValueType(token),
        _ => unreachable!(),
    };
    let setter = method(
        &mut vm,
        assembly,
        "System.IO.Stream",
        "set_Position",
        vec![TypeSig::I8],
        TypeSig::Void,
    );
    let constructor = method(
        &mut vm,
        assembly,
        "System.Reflection.ManifestResourceInfo",
        ".ctor",
        vec![assembly_sig.clone(), TypeSig::String, location],
        TypeSig::Void,
    );
    let lookup = method(
        &mut vm,
        assembly,
        "System.Reflection.Assembly",
        "GetManifestResourceInfo",
        vec![TypeSig::String],
        info_sig,
    );
    let mut equality = method(
        &mut vm,
        assembly,
        "System.Reflection.Assembly",
        "op_Equality",
        vec![assembly_sig.clone(), assembly_sig],
        TypeSig::Bool,
    );
    equality.signature.has_this = false;
    let before_stream = vm.heap.get(object).unwrap().clone();
    let before_info = vm.heap.get(descriptor).unwrap().clone();
    let stats = vm.heap.stats();
    for (valid, args) in [
        (setter, vec![stream.clone(), Value::I64(123)]),
        (
            constructor,
            vec![
                Value::Object(descriptor),
                reflected.clone(),
                name.clone(),
                Value::I32(5),
            ],
        ),
        (lookup, vec![reflected.clone(), name]),
        (equality, vec![reflected, Value::Null]),
    ] {
        for bad in malformed(&valid) {
            let result = vm.assembly_resources_call(&bad, &args).unwrap();
            assert!(
                matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
                "{bad:?}: {result:?}"
            );
            assert_eq!(vm.heap.get(object).unwrap(), &before_stream);
            assert_eq!(vm.heap.get(descriptor).unwrap(), &before_info);
            assert_eq!(vm.heap.stats(), stats);
        }
    }
    // A real method name must still belong to the selected interface/type.
    let capacity = method(
        &mut vm,
        assembly,
        "System.IO.Stream",
        "get_Capacity",
        vec![],
        TypeSig::I8,
    );
    let wrong_interface = method(
        &mut vm,
        assembly,
        "System.IDisposable",
        "ReadByte",
        vec![],
        TypeSig::I4,
    );
    for bad in [capacity, wrong_interface] {
        assert!(matches!(
            vm.assembly_resources_call(&bad, &[stream.clone()]).unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
    }
    assert_eq!(vm.heap.get(object).unwrap(), &before_stream);
}

#[test]
fn resource_stream_private_callback_admission_keeps_guest_signatures_strict() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(IMAGE).unwrap();
    let stream = open(&mut vm, assembly);
    let object = stream.as_object().unwrap();
    let mut callback = method(&mut vm, usize::MAX, "System.IO.Stream", "get_CanRead", vec![], TypeSig::MVar(0));
    callback.method_args = vec![TypeHandle::builtin(2)];
    assert_eq!(vm.assembly_resources_call(&callback, &[stream.clone()]).unwrap().unwrap(), Some(Value::I32(1)));
    let before = vm.heap.get(object).unwrap().clone();
    let stats = vm.heap.stats();
    let mut rejected = malformed(&callback);
    let mut guest = callback.clone(); guest.assembly = assembly; rejected.push(guest);
    let mut token = callback.clone(); token.method_token = Some(0x0a00_0001); rejected.push(token);
    let mut result = callback.clone(); result.method_args[0] = TypeHandle::builtin(8); rejected.push(result);
    let mut index = callback.clone(); index.signature.return_type = TypeSig::MVar(1); rejected.push(index);
    let mut other = callback; other.owner = vm.builtin_type("System.Reflection.Assembly"); rejected.push(other);
    for rejected in rejected {
        assert!(vm.assembly_resources_call(&rejected, &[stream.clone()]).unwrap().is_err(), "{rejected:?}");
        assert_eq!(vm.heap.get(object).unwrap(), &before);
        assert_eq!(vm.heap.stats(), stats);
    }
}

#[test]
fn resource_stream_runs_real_internal_read_and_close_callbacks() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig { gc_stress: stress, ..RuntimeConfig::default() });
        let assembly = vm.load_assembly(IMAGE).unwrap();
        let stream = open(&mut vm, assembly);
        let _root = vm.heap.root(stream.as_object().unwrap()).unwrap();
        let owner = vm.builtin_type("System.IO.Stream");
        assert_eq!(vm.async_interface_call(stream.clone(), owner.clone(), "get_CanRead", &[],
            TypeHandle::builtin(2), &[]).unwrap(), Some(Value::I32(1)));
        let bytes = vm.compound_type(TypeHandle::builtin(5), CompoundTypeKind::Vector).unwrap();
        let array = vm.make_array(TypeHandle::builtin(5), vec![Value::I32(99); 4]).unwrap();
        let _buffer_root = vm.heap.root(array).unwrap();
        assert_eq!(vm.async_interface_call(stream.clone(), owner.clone(), "Read",
            &[bytes, TypeHandle::builtin(8), TypeHandle::builtin(8)], TypeHandle::builtin(8),
            &[Value::Object(array), Value::I32(1), Value::I32(2)]).unwrap(), Some(Value::I32(2)));
        assert_eq!(vm.array_elements(&Value::Object(array)).unwrap(),
            vec![Value::I32(99), Value::I32(0), Value::I32(1), Value::I32(99)]);
        assert_eq!(vm.async_interface_call(stream.clone(), owner.clone(), "Close", &[],
            TypeHandle::builtin(1), &[]).unwrap(), None);
        assert_eq!(vm.async_interface_call(stream, owner, "get_CanRead", &[],
            TypeHandle::builtin(2), &[]).unwrap(), Some(Value::I32(0)));
    }
}

#[test]
fn resource_forwarding_cycles_fail_without_managed_allocation() {
    let mut vm = Runtime::new();
    let first = vm.load_assembly(CYCLE_A).unwrap();
    vm.load_assembly(CYCLE_B).unwrap();
    let stats = vm.heap.stats();
    let result = vm.resolve_manifest_resource(first, &"cycle".encode_utf16().collect::<Vec<_>>());
    assert!(matches!(result, Err(Error::TypeLoad(message)) if message.contains("cyclic")));
    assert_eq!(vm.heap.stats(), stats);
}

#[test]
fn resource_forwarding_depth_has_a_bounded_failure() {
    fn rewrite(bytes: &mut [u8], old: &[u8], new: &[u8]) {
        assert_eq!(old.len(), new.len());
        for at in 0..=bytes.len() - old.len() {
            if &bytes[at..at + old.len()] == old {
                bytes[at..at + old.len()].copy_from_slice(new);
            }
        }
    }
    let old_a = b"AssemblyResourceCycleA";
    let old_b = b"AssemblyResourceCycleB";
    let mut vm = Runtime::new();
    for index in 0..129 {
        let mut image = CYCLE_A.to_vec();
        let name = format!("R{:0width$}", index, width = old_a.len() - 1);
        let next = format!("R{:0width$}", index + 1, width = old_b.len() - 1);
        rewrite(&mut image, old_a, name.as_bytes());
        rewrite(&mut image, old_b, next.as_bytes());
        vm.load_assembly(&image).unwrap();
    }
    let result = vm.resolve_manifest_resource(0, &"cycle".encode_utf16().collect::<Vec<_>>());
    assert!(
        matches!(result, Err(Error::TypeLoad(message)) if message.contains("depth exceeds 128"))
    );
}

#[test]
fn resource_info_fields_trace_and_release_managed_references() {
    for gc_stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress,
            ..RuntimeConfig::default()
        });
        let text = vm.string("not-interned-resource-filename").unwrap();
        let descriptor = vm
            .resource_instance(
                "System.Reflection.ManifestResourceInfo",
                &[
                    (REFERENCED, Value::Null),
                    (FILE_NAME, Value::Object(text)),
                    (LOCATION, Value::I32(0)),
                ],
            )
            .unwrap()
            .as_object()
            .unwrap();
        let root = vm.root(descriptor).unwrap();
        vm.collect_garbage().unwrap();
        assert_eq!(
            vm.resource_field(descriptor, FILE_NAME).unwrap(),
            Value::Object(text)
        );
        assert_eq!(
            vm.string_value(&Value::Object(text)).unwrap(),
            "not-interned-resource-filename"
                .encode_utf16()
                .collect::<Vec<_>>()
        );
        drop(root);
        vm.collect_garbage().unwrap();
        assert!(matches!(
            vm.heap.get(descriptor),
            Err(Error::InvalidHandle(_))
        ));
        assert!(matches!(vm.heap.get(text), Err(Error::InvalidHandle(_))));
    }
}

#[test]
fn resource_copy_is_metered_and_releases_temporary_roots_on_error() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(IMAGE).unwrap();
    let source = open(&mut vm, assembly);
    let memory = vm.builtin_type("System.IO.MemoryStream");
    let destination = vm.new_object(&memory).unwrap();
    let ctor = method(
        &mut vm,
        assembly,
        "System.IO.MemoryStream",
        ".ctor",
        vec![],
        TypeSig::Void,
    );
    vm.io_call(&ctor, &[Value::Object(destination)])
        .unwrap()
        .unwrap();
    let stream_sig = class(&vm, assembly, "System.IO.Stream");
    let copy = method(
        &mut vm,
        assembly,
        "System.IO.Stream",
        "CopyTo",
        vec![stream_sig, TypeSig::I4],
        TypeSig::Void,
    );
    vm.steps = 0;
    vm.config.max_steps = Some(2);
    let result = vm
        .assembly_resources_call(
            &copy,
            &[source.clone(), Value::Object(destination), Value::I32(1)],
        )
        .unwrap();
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(
        vm.resource_field(source.as_object().unwrap(), POSITION)
            .unwrap(),
        Value::I64(2)
    );
    // The early error must drop CopyTo's temporary host roots.
    vm.collect_garbage().unwrap();
    assert!(matches!(
        vm.heap.get(source.as_object().unwrap()),
        Err(Error::InvalidHandle(_))
    ));
    assert!(matches!(
        vm.heap.get(destination),
        Err(Error::InvalidHandle(_))
    ));
}
