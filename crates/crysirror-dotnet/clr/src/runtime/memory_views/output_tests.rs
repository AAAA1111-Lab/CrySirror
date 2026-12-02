//! Host inputs can supply readonly or mis-typed output descriptors directly.
//! Their admission must precede destination writes.
use super::*;

fn span_type(vm: &mut Runtime, element: TypeHandle, readonly: bool) -> TypeHandle {
    let mut ty = vm.builtin_type(if readonly {
        "System.ReadOnlySpan`1"
    } else {
        "System.Span`1"
    });
    ty.generic_args = vec![element];
    ty
}

fn byte_address(
    vm: &mut Runtime,
    target: &TypeHandle,
    readonly: bool,
) -> (ObjectRef, ManagedByRef) {
    let owner = vm
        .make_array(TypeHandle::builtin(5), vec![Value::I32(0); 16])
        .unwrap();
    let input_type = span_type(vm, TypeHandle::builtin(5), readonly);
    let output_type = span_type(vm, target.clone(), readonly);
    let input = vm
        .span_from_array(&input_type, Value::Object(owner), 0, None)
        .unwrap();
    let output = vm
        .memory_view_cast(&input, &TypeHandle::builtin(5), target, &output_type)
        .unwrap();
    (owner, vm.span_element_address(&output, 0).unwrap())
}

fn bad_outputs(vm: &mut Runtime) -> Vec<(ObjectRef, ManagedByRef)> {
    let mut outputs = vec![
        byte_address(vm, &TypeHandle::builtin(8), true),
        byte_address(vm, &TypeHandle::builtin(3), false),
        byte_address(vm, &TypeHandle::builtin(9), false),
    ];
    let module = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/MemoryViewsDev24Fixture.dll"
        ))
        .unwrap();
    let pair = vm
        .find_type(module, "MemoryViewsDev24Fixtures.Pair")
        .unwrap();
    let token = vm
        .assembly(module)
        .unwrap()
        .type_def(pair.token)
        .unwrap()
        .fields
        .iter()
        .copied()
        .find(|token| vm.assembly(module).unwrap().field(*token).unwrap().name == "B")
        .unwrap();
    let (owner, parent) = byte_address(vm, &pair, true);
    outputs.push((
        owner,
        ManagedByRef::StructField {
            parent: Box::new(parent),
            field: FieldHandle::new(module, token, pair),
        },
    ));
    outputs
}

fn method(
    vm: &mut Runtime,
    image: &[u8],
    owner: &str,
    name: &str,
    parameters: &[&str],
) -> ExternalMethod {
    let parsed = Assembly::parse(image).unwrap();
    let loaded = vm
        .assemblies
        .iter()
        .position(|assembly| assembly.name == parsed.name);
    let module = loaded.unwrap_or_else(|| vm.load_assembly(image).unwrap());
    let assembly = vm.assembly(module).unwrap();
    let tokens: Vec<_> = assembly
        .method_specs
        .iter()
        .map(|row| row.token)
        .chain(
            assembly
                .member_refs
                .iter()
                .filter(|row| row.name == name)
                .map(|row| row.token),
        )
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(method)) = vm.resolve_method(module, token, &[], &[]) else {
            continue;
        };
        if method.name == name
            && vm.base_type_name(&method.owner).unwrap() == owner
            && vm
                .external_key(&method)
                .is_ok_and(|key| key.parameter_types == parameters)
        {
            return method;
        }
    }
    panic!("independent fixture does not declare {owner}::{name}({parameters:?})");
}

fn invoke(vm: &mut Runtime, method: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    vm.invoke_target(CallTarget::External(method.clone()), args.to_vec())
}

fn formatting_inputs(vm: &mut Runtime) -> (ObjectRef, Value, Value) {
    let owner = vm
        .make_array(TypeHandle::builtin(3), vec![Value::I32(63); 32])
        .unwrap();
    let destination = span_type(vm, TypeHandle::builtin(3), false);
    let empty = span_type(vm, TypeHandle::builtin(3), true);
    (
        owner,
        vm.span_from_array(&destination, Value::Object(owner), 0, None)
            .unwrap(),
        vm.span_from_array(&empty, Value::Null, 0, None).unwrap(),
    )
}

#[test]
fn enum_byte_alias_outputs_reject_before_formatting_destination_mutation() {
    let mut vm = Runtime::new();
    let method = method(
        &mut vm,
        include_bytes!("../../../tests/fixtures/EnumDev23Fixture.dll"),
        "System.Enum",
        "TryFormat",
        &[
            "EnumDev23Fixtures.Bits",
            "System.Span`1[System.Char]",
            "System.Int32&",
            "System.ReadOnlySpan`1[System.Char]",
        ],
    );
    let (chars, destination, format) = formatting_inputs(&mut vm);
    let original_chars = vm.array_elements(&Value::Object(chars)).unwrap();
    for (owner, address) in bad_outputs(&mut vm) {
        let original_output = vm.array_elements(&Value::Object(owner)).unwrap();
        let before = vm.heap.stats();
        let roots = vm.transient_roots.len();
        let result = invoke(
            &mut vm,
            &method,
            &[
                Value::I32(5),
                destination.clone(),
                Value::ByRef(address),
                format.clone(),
            ],
        );
        assert!(
            matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
            "{result:?}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(chars)).unwrap(),
            original_chars
        );
        assert_eq!(
            vm.array_elements(&Value::Object(owner)).unwrap(),
            original_output
        );
        assert_eq!(vm.heap.stats(), before);
        assert_eq!(vm.transient_roots.len(), roots);
    }
    let (_, address) = byte_address(&mut vm, &TypeHandle::builtin(8), false);
    assert_eq!(
        invoke(
            &mut vm,
            &method,
            &[
                Value::I32(5),
                destination,
                Value::ByRef(address.clone()),
                format
            ]
        )
        .unwrap(),
        Some(Value::I32(1))
    );
    assert!(vm.read_byref(&address).unwrap().as_i32().unwrap() > 0);
    assert_ne!(
        vm.array_elements(&Value::Object(chars)).unwrap(),
        original_chars
    );
}

#[test]
fn numeric_byte_alias_outputs_reject_before_formatting_destination_mutation() {
    let mut vm = Runtime::new();
    let method = method(
        &mut vm,
        include_bytes!("../../../tests/fixtures/NumericTypesDev18Fixture.dll"),
        "System.Int128",
        "TryFormat",
        &[
            "System.Span`1[System.Char]",
            "System.Int32&",
            "System.ReadOnlySpan`1[System.Char]",
            "System.IFormatProvider",
        ],
    );
    let number = vm.default_value(&method.owner).unwrap();
    let (chars, destination, format) = formatting_inputs(&mut vm);
    let original_chars = vm.array_elements(&Value::Object(chars)).unwrap();
    for (owner, address) in bad_outputs(&mut vm) {
        let original_output = vm.array_elements(&Value::Object(owner)).unwrap();
        let before = vm.heap.stats();
        let roots = vm.transient_roots.len();
        let result = invoke(
            &mut vm,
            &method,
            &[
                number.clone(),
                destination.clone(),
                Value::ByRef(address),
                format.clone(),
                Value::Null,
            ],
        );
        assert!(
            matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
            "{result:?}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(chars)).unwrap(),
            original_chars
        );
        assert_eq!(
            vm.array_elements(&Value::Object(owner)).unwrap(),
            original_output
        );
        assert_eq!(vm.heap.stats(), before);
        assert_eq!(vm.transient_roots.len(), roots);
    }
    let (_, address) = byte_address(&mut vm, &TypeHandle::builtin(8), false);
    assert_eq!(
        invoke(
            &mut vm,
            &method,
            &[
                number,
                destination,
                Value::ByRef(address.clone()),
                format,
                Value::Null
            ]
        )
        .unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(vm.read_byref(&address).unwrap(), Value::I32(1));
    assert_eq!(
        vm.array_elements(&Value::Object(chars)).unwrap()[0],
        Value::I32(48)
    );
}

#[test]
fn json_byte_alias_outputs_reject_readonly_and_erased_integral_types() {
    let mut vm = Runtime::new();
    let image = include_bytes!("../../../tests/fixtures/JsonFixture.dll");
    let parse = method(
        &mut vm,
        image,
        "System.Text.Json.JsonDocument",
        "Parse",
        &["System.String", "System.Text.Json.JsonDocumentOptions"],
    );
    let root = method(
        &mut vm,
        image,
        "System.Text.Json.JsonDocument",
        "get_RootElement",
        &[],
    );
    let read = method(
        &mut vm,
        image,
        "System.Text.Json.JsonElement",
        "TryGetInt32",
        &["System.Int32&"],
    );
    let input = Value::Object(vm.string("123").unwrap());
    let options = vm.builtin_type("System.Text.Json.JsonDocumentOptions");
    let options = vm.default_value(&options).unwrap();
    let document = invoke(&mut vm, &parse, &[input, options]).unwrap().unwrap();
    let _document = vm.heap.root(document.as_object().unwrap()).unwrap();
    let value = invoke(&mut vm, &root, &[document]).unwrap().unwrap();
    for (owner, address) in bad_outputs(&mut vm) {
        let original_output = vm.array_elements(&Value::Object(owner)).unwrap();
        let before = vm.heap.stats();
        let roots = vm.transient_roots.len();
        let result = invoke(&mut vm, &read, &[value.clone(), Value::ByRef(address)]);
        assert!(
            matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
            "{result:?}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(owner)).unwrap(),
            original_output
        );
        assert_eq!(vm.heap.stats(), before);
        assert_eq!(vm.transient_roots.len(), roots);
    }
    let (_, address) = byte_address(&mut vm, &TypeHandle::builtin(8), false);
    assert_eq!(
        invoke(&mut vm, &read, &[value, Value::ByRef(address.clone())]).unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(vm.read_byref(&address).unwrap(), Value::I32(123));
}
