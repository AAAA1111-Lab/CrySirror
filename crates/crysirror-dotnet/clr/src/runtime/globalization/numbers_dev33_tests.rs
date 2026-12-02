use super::*;

fn hex(units: &[u16]) -> String {
    units.iter().map(|n| format!("{n:04X}")).collect::<Vec<_>>().join(",")
}
fn snapshot(profile: &NumberFormat) -> String {
    let mut cells = profile.strings.iter().map(|s| hex(s)).collect::<Vec<_>>();
    cells.extend(profile.integers.iter().map(i32::to_string));
    cells.extend(profile.groups.iter().map(|g| g.iter().map(i32::to_string).collect::<Vec<_>>().join(",")));
    cells.extend(profile.native_digits.iter().map(|d| hex(d)));
    cells.join("|")
}

#[test]
fn every_fixed_coreclr8_culture_number_profile_matches_explicit_icu() {
    let mut failures = Vec::new();
    let mut count = 0;
    for line in include_str!("../../../tests/fixtures/dev33_number_culture_profiles.tsv").lines() {
        let (name, expected) = line.split_once('\t').unwrap();
        let actual = if name.is_empty() { Ok(NumberFormat::invariant()) } else { icu::numbers::format(name) };
        match actual {
            Ok(actual) => {
                let actual = snapshot(&actual);
                if actual != expected { failures.push(format!("{name}: expected {expected}; actual {actual}")); }
            }
            Err(error) => failures.push(format!("{name}: {error:?}")),
        }
        count += 1;
    }
    assert_eq!(count, 870);
    assert!(failures.is_empty(), "{} differing locale profiles\n{}", failures.len(), failures.join("\n"));
}

fn number_sample(vm: &mut Runtime, owner: &str) -> Value {
    match owner {
        "System.Int32" => Value::I32(1000),
        "System.Int128" => numeric_types::scalar_bits(vm, owner, 1000).unwrap(),
        "System.Half" => numeric_types::half_from_double(vm, 1000.0),
        "System.Single" => Value::F32(1000.0),
        "System.Double" => Value::F64(1000.0),
        "System.Decimal" => decimal::from_integer_words(vm, [1000, 0, 0], false),
        _ => panic!("unexpected sample type"),
    }
}

fn number_method(vm: &mut Runtime, owner: &str, element: Option<u32>) -> ExternalMethod {
    let provider = vm.builtin_type("System.IFormatProvider");
    let parameters = if let Some(element) = element {
        let span = vm.builtin_type("System.Span`1");
        let readonly = vm.builtin_type("System.ReadOnlySpan`1");
        vec![
            TypeSig::GenericInst { is_value_type: true, base: span.token,
                args: vec![if element == 3 { TypeSig::Char } else { TypeSig::U1 }] },
            TypeSig::ByRef(Box::new(TypeSig::I4)),
            TypeSig::GenericInst { is_value_type: true, base: readonly.token, args: vec![TypeSig::Char] },
            TypeSig::Class(provider.token),
        ]
    } else { vec![TypeSig::String, TypeSig::Class(provider.token)] };
    ExternalMethod {
        owner: vm.builtin_type(owner), name: if element.is_some() { "TryFormat" } else { "ToString" }.into(),
        assembly: usize::MAX, method_args: vec![], method_token: None,
        signature: MethodSig { has_this: true, explicit_this: false, generic_arity: 0,
            calling_convention: 0, sentinel: None, params: parameters,
            return_type: if element.is_some() { TypeSig::Bool } else { TypeSig::String } },
    }
}

fn number_span(vm: &mut Runtime, data: Value, element: u32, writable: bool) -> Value {
    let mut ty = vm.builtin_type(if writable { "System.Span`1" } else { "System.ReadOnlySpan`1" });
    ty.generic_args = vec![TypeHandle::builtin(element)];
    vm.span_from_array(&ty, data, 0, None).unwrap()
}

fn expanded_number_provider(vm: &mut Runtime, separator: u16) -> Value {
    let value = vm.global_instance(NUMBER_INFO, &[]).unwrap();
    let mut profile = NumberFormat::invariant();
    profile.groups[0] = vec![1];
    profile.strings[3] = vec![separator; 32];
    vm.number_initialize(&value, &profile, false).unwrap();
    value
}

const NUMBER_SAMPLES: [&str; 6] = ["System.Int32", "System.Int128", "System.Half", "System.Single", "System.Double", "System.Decimal"];

#[test]
fn expanded_numeric_strings_obey_admission_and_recover_in_the_same_runtime() {
    for owner in NUMBER_SAMPLES {
        let mut vm = Runtime::new();
        let provider = expanded_number_provider(&mut vm, b'_' as u16);
        let number = number_sample(&mut vm, owner);
        let grouped = Value::Object(vm.string("N0").unwrap());
        let plain = Value::Object(vm.string("F0").unwrap());
        let method = number_method(&mut vm, owner, None);
        let mut limits = vm.heap.resource_limits().clone();
        limits.max_string_code_units = Some(64);
        vm.heap.set_resource_limits(limits).unwrap();
        let before = vm.heap.stats().allocated_objects;
        let result = vm.call_external(&method, &[number.clone(), grouped, provider.clone()]);
        assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(ref message)))
            if message.contains("UTF-16 string length") && message.contains("requested 100")), "{owner}: {result:?}");
        assert_eq!(before, vm.heap.stats().allocated_objects, "{owner}");
        assert!(vm.transient_roots.is_empty(), "{owner}");
        let Some(Value::Object(result)) = vm.call_external(&method, &[number, plain, provider]).unwrap()
            else { panic!("{owner}: expected a recovered string") };
        assert_eq!(vm.get_string(result).unwrap(), "1000", "{owner}");
    }
}

#[test]
fn numeric_span_work_failure_preserves_buffers_and_needs_no_new_object_slot() {
    for owner in NUMBER_SAMPLES {
        for element in [3, 5] {
            let mut vm = Runtime::new();
            let provider = expanded_number_provider(&mut vm, 0x4e2d);
            let number = number_sample(&mut vm, owner);
            let grouped = Value::Object(vm.string("N0").unwrap());
            let plain = Value::Object(vm.string("F0").unwrap());
            let format = number_span(&mut vm, grouped, 3, false);
            let small_format = number_span(&mut vm, plain, 3, false);
            let storage = vm.make_array(TypeHandle::builtin(element), vec![Value::I32(35); 512]).unwrap();
            let counts = vm.make_array(TypeHandle::builtin(8), vec![Value::I32(73)]).unwrap();
            let destination = number_span(&mut vm, Value::Object(storage), element, true);
            let empty = number_span(&mut vm, Value::Null, element, true);
            let out = Value::ByRef(ManagedByRef::ArrayElement { array: counts, index: 0 });
            let method = number_method(&mut vm, owner, Some(element));
            let mut limits = vm.heap.resource_limits().clone();
            limits.max_live_objects = Some(vm.heap.resource_usage().unwrap().live_objects);
            limits.max_string_code_units = Some(64);
            vm.heap.set_resource_limits(limits).unwrap();
            let before = vm.heap.stats().allocated_objects;
            vm.config.max_steps = Some(80);
            vm.steps = 0;
            let result = vm.call_external(&method,
                &[number.clone(), destination.clone(), out.clone(), format.clone(), provider.clone()]);
            assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))), "{owner}/{element}: {result:?}");
            assert_eq!(vm.array_elements(&Value::Object(storage)).unwrap(), vec![Value::I32(35); 512]);
            assert_eq!(vm.array_elements(&Value::Object(counts)).unwrap(), vec![Value::I32(73)]);
            assert_eq!(before, vm.heap.stats().allocated_objects);
            assert!(vm.transient_roots.is_empty());

            // A subsequent small format succeeds under the same work budget.
            vm.steps = 0;
            assert_eq!(vm.call_external(&method,
                &[number.clone(), destination.clone(), out.clone(), small_format, provider.clone()]).unwrap(), Some(Value::I32(1)));
            assert_eq!(vm.array_elements(&Value::Object(counts)).unwrap(), vec![Value::I32(4)]);
            let expected_prefix = vec![Value::I32(49), Value::I32(48), Value::I32(48), Value::I32(48)];
            assert_eq!(&vm.array_elements(&Value::Object(storage)).unwrap()[..4], expected_prefix.as_slice());

            vm.config.max_steps = None;
            let unchanged = vm.array_elements(&Value::Object(storage)).unwrap();
            assert_eq!(vm.call_external(&method,
                &[number.clone(), empty, out.clone(), format.clone(), provider.clone()]).unwrap(), Some(Value::I32(0)));
            assert_eq!(vm.array_elements(&Value::Object(counts)).unwrap(), vec![Value::I32(0)]);
            assert_eq!(vm.array_elements(&Value::Object(storage)).unwrap(), unchanged);

            // Existing spans admit output longer than max_string_code_units,
            // even while every managed object slot is already occupied.
            assert_eq!(vm.call_external(&method,
                &[number, destination, out, format, provider]).unwrap(), Some(Value::I32(1)));
            let separator = "中".repeat(32);
            let expected = format!("1{separator}0{separator}0{separator}0");
            let units: Vec<Value> = if element == 3 {
                expected.encode_utf16().map(|n| Value::I32(i32::from(n))).collect()
            } else { expected.bytes().map(|n| Value::I32(i32::from(n))).collect() };
            assert_eq!(vm.array_elements(&Value::Object(counts)).unwrap(), vec![Value::I32(units.len() as i32)]);
            let actual = vm.array_elements(&Value::Object(storage)).unwrap();
            assert_eq!(&actual[..units.len()], units.as_slice());
            assert!(actual[units.len()..].iter().all(|n| *n == Value::I32(35)));
            assert_eq!(before, vm.heap.stats().allocated_objects);
            assert!(vm.transient_roots.is_empty());
        }
    }
}

#[test]
fn numeric_output_counts_utf8_symbol_boundaries_and_checked_storage() {
    let mut vm = Runtime::new();
    let mut profile = NumberFormat::invariant();
    profile.integers[4] = 2; // currency + negative sign + digits
    profile.strings[4] = vec![0xd800];
    profile.strings[1] = vec![0xdc00];
    let mut limits = vm.heap.resource_limits().clone();
    limits.max_live_objects = Some(0);
    limits.max_string_code_units = Some(0);
    vm.heap.set_resource_limits(limits).unwrap();
    assert!(vm.number_format_output(Some(&profile), "(¤1)", "C0", true,
        NumberFormatTarget::Span(6), |vm, count| vm.global_work(count)).unwrap().is_none());
    let bytes = vm.number_format_output(Some(&profile), "(¤1)", "C0", true,
        NumberFormatTarget::Span(7), |vm, count| vm.global_work(count)).unwrap().unwrap();
    assert_eq!(bytes, vec![0xef, 0xbf, 0xbd, 0xef, 0xbf, 0xbd, b'1' as u16]);
    let chars = vm.number_format_output(Some(&profile), "(¤1)", "C0", false,
        NumberFormatTarget::Buffer, |vm, count| vm.global_work(count)).unwrap().unwrap();
    assert_eq!(chars, vec![0xd800, 0xdc00, b'1' as u16]);
    assert!(matches!(number_output_storage(usize::MAX), Err(Error::ResourceLimit(_))));
    let recovered = vm.number_format_output(None, "7", "D", false,
        NumberFormatTarget::Buffer, |vm, count| vm.global_work(count)).unwrap().unwrap();
    assert_eq!(recovered, vec![b'7' as u16]);
    assert_eq!(vm.heap.stats().allocated_objects, 0);
    assert!(vm.transient_roots.is_empty());
}
