//! Managed span entry points for the selected CoreCLR 8 Decimal contract.
//! Values are numerical words/code units, independent of native endian/layout.
//! No raw pointer, OS service, host numeric parser or floating conversion is used.
use super::*;

enum Shape {
    Scalar(TypeSig),
    Named(&'static str, bool),
    Span(u32, bool),
    ByRef(Box<Shape>),
}

fn scalar(sig: TypeSig) -> Shape {
    Shape::Scalar(sig)
}

fn decimal() -> Shape {
    Shape::Named(NAME, true)
}

fn provider() -> Shape {
    Shape::Named("System.IFormatProvider", false)
}

fn output(shape: Shape) -> Shape {
    Shape::ByRef(Box::new(shape))
}

fn shape(vm: &mut Runtime, e: &ExternalMethod, sig: &TypeSig, expected: &Shape) -> bool {
    match (expected, sig) {
        (Shape::Scalar(expected), actual) => expected == actual,
        (Shape::ByRef(expected), TypeSig::ByRef(actual)) => shape(vm, e, actual, expected),
        (Shape::Named(name, value), TypeSig::Class(_) | TypeSig::ValueType(_)) => {
            *value == matches!(sig, TypeSig::ValueType(_))
                && vm
                    .resolve_sig(e.assembly, sig, &[], &[])
                    .ok()
                    .is_some_and(|ty| {
                        ty.is_builtin()
                            && ty.generic_args.is_empty()
                            && vm.base_type_name(&ty).ok().as_deref() == Some(*name)
                    })
        }
        (
            Shape::Span(element, writable),
            TypeSig::GenericInst {
                is_value_type: true,
                args,
                ..
            },
        ) => {
            let element_sig = match *element {
                3 => TypeSig::Char,
                5 => TypeSig::U1,
                8 => TypeSig::I4,
                _ => return false,
            };
            args == &[element_sig]
                && vm
                    .resolve_sig(e.assembly, sig, &[], &[])
                    .ok()
                    .is_some_and(|ty| {
                        ty.is_builtin()
                            && ty.generic_args == [TypeHandle::builtin(*element)]
                            && vm.base_type_name(&ty).ok().as_deref()
                                == Some(if *writable {
                                    "System.Span`1"
                                } else {
                                    "System.ReadOnlySpan`1"
                                })
                    })
        }
        _ => false,
    }
}

fn signature(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    instance: bool,
    parameters: &[Shape],
    result: &Shape,
) -> bool {
    let s = &e.signature;
    e.owner.generic_args.is_empty()
        && e.method_args.is_empty()
        && s.generic_arity == 0
        && s.has_this == instance
        && !s.explicit_this
        && s.calling_convention == 0
        && s.sentinel.is_none()
        && s.params.len() == parameters.len()
        && args.len() == parameters.len() + usize::from(instance)
        && s.params
            .iter()
            .zip(parameters)
            .all(|(actual, expected)| shape(vm, e, actual, expected))
        && shape(vm, e, &s.return_type, result)
}

#[derive(Clone)]
struct View {
    span: Value,
    len: usize,
    element: u32,
}

fn view(vm: &Runtime, value: &Value, element: u32, writable: bool) -> Result<View> {
    let (ty, storage, start, len) = vm.span_parts(value)?;
    if ty.generic_args != [TypeHandle::builtin(element)]
        || vm.base_type_name(&ty)?
            != if writable {
                "System.Span`1"
            } else {
                "System.ReadOnlySpan`1"
            }
    {
        return Err(invalid("incorrect Decimal span type"));
    }
    vm.span_validate(value)?;
    Ok(View {
        span: vm.span_view(&ty, storage, start, len),
        len: len as usize,
        element,
    })
}

fn words(vm: &Runtime, view: &View) -> Result<Vec<i32>> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(view.len)
        .map_err(|_| managed("System.OutOfMemoryException", "Decimal span buffer"))?;
    for value in vm.span_elements(&view.span)?.1 {
        let word = value.as_i32()?;
        // Preserve declared unsigned code-unit width for evaluation-stack I32 slots.
        result.push(match view.element {
            3 => i32::from(word as u16),
            5 => i32::from(word as u8),
            _ => word,
        });
    }
    Ok(result)
}

fn write(vm: &mut Runtime, view: &View, values: &[i32]) -> Result<()> {
    if values.len() > view.len {
        return Err(invalid("Decimal span write exceeds destination"));
    }
    let values = values
        .iter()
        .map(|word| Value::I32(*word))
        .collect::<Vec<_>>();
    vm.span_write_values(&view.span, 0, &values)
}

fn out_ref(vm: &mut Runtime, value: &Value, decimal_output: bool) -> Result<ManagedByRef> {
    let Value::ByRef(address) = value else {
        return Err(invalid("Decimal output must be a managed reference"));
    };
    let expected = if decimal_output {
        vm.builtin_type(NAME)
    } else {
        TypeHandle::builtin(8)
    };
    vm.validate_memory_view_output(address, Some(&expected))?;
    // A malformed/readonly output cannot leave a written destination behind.
    let mut root = address;
    while let ManagedByRef::StructField { parent, .. } = root {
        root = parent;
    }
    if matches!(root, ManagedByRef::StringElement { .. })
        || matches!(root, ManagedByRef::Static(field) if field.owner.is_builtin())
    {
        return Err(invalid("Decimal output reference is readonly"));
    }
    let current = vm.read_byref(address)?;
    if if decimal_output {
        !matches!(current, Value::Struct(_)) || vm.decimal_read(&current)?.is_none()
    } else {
        !matches!(current, Value::I32(_))
    } {
        return Err(invalid(
            "Decimal output reference has an incorrect value type",
        ));
    }
    Ok(address.clone())
}

fn parse_text(vm: &Runtime, input: &View) -> Result<String> {
    let input_words = words(vm, input)?;
    let mut text = String::new();
    text.try_reserve_exact(input.len)
        .map_err(|_| managed("System.OutOfMemoryException", "Decimal span text"))?;
    // Every accepted code unit of the selected invariant numeric grammar is
    // ASCII. Reject non-ASCII and malformed UTF-8/UTF-16 without text repair.
    for word in input_words {
        if !(0..=0x7f).contains(&word) {
            return Err(format_error());
        }
        text.push(word as u8 as char);
    }
    Ok(text)
}

fn format_text(vm: &Runtime, input: &View) -> Result<String> {
    let units = words(vm, input)?;
    // ParseFormatSpecifier's NUL/leading-zero semantics matter for Span slices:
    // "F" uses default precision, while "F\0" has explicit zero precision.
    let Some(&first) = units.first().filter(|&&unit| unit != 0) else {
        return Ok(String::new());
    };
    if first > 0x7f || !(first as u8).is_ascii_alphabetic() {
        return Err(Error::Unsupported(
            "custom Decimal formatting is not implemented".into(),
        ));
    }
    let kind = first as u8 as char;
    let mut precision = 0u32;
    let mut at = 1;
    while at < units.len() && (i32::from(b'0')..=i32::from(b'9')).contains(&units[at]) {
        if precision >= 100_000_000 {
            return Err(format_error());
        }
        precision = precision * 10 + (units[at] - i32::from(b'0')) as u32;
        at += 1;
    }
    if at < units.len() && units[at] != 0 {
        return Err(Error::Unsupported(
            "custom Decimal formatting is not implemented".into(),
        ));
    }
    if !matches!(kind, 'G' | 'g' | 'F' | 'f' | 'N' | 'n' | 'E' | 'e' | 'C' | 'c' | 'P' | 'p') {
        return Err(format_error());
    }
    if units.len() == 1 {
        Ok(kind.to_string())
    } else {
        Ok(format!("{kind}{precision}"))
    }
}

fn validate_styles(vm: &mut Runtime, styles: i32, utf8: bool) -> VmResult<i32> {
    // .NET 8's byte-span overloads intentionally follow their actual Integer
    // validator. Hex/BinaryNumber alone pass validation, but the Decimal number
    // parser still reads decimal digits. The char overloads reject both flags.
    let invalid_flags = styles < 0 || styles & !0x7ff != 0;
    let invalid_radix = if utf8 {
        styles & 0x600 != 0 && styles & !0x203 != 0 && styles & !0x403 != 0
    } else {
        styles & 0x600 != 0
    };
    if invalid_flags || invalid_radix {
        return Err(vm.completion_parameter_error("System.ArgumentException", "style"));
    }
    if styles & 0x100 != 0 {
        return Err(
            Error::Unsupported("Decimal currency parsing is not implemented".into()).into(),
        );
    }
    Ok(styles & 0x1ff)
}

fn construct(vm: &mut Runtime, e: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    if !signature(
        vm,
        e,
        args,
        true,
        &[Shape::Span(8, false)],
        &scalar(TypeSig::Void),
    ) {
        return Err(unsupported(e));
    }
    let input = view(vm, &args[1], 8, false)?;
    if input.len != 4 {
        return Err(argument("Decimal bits span must contain four elements").into());
    }
    let input_words = words(vm, &input)?;
    let flags = input_words[3] as u32;
    let scale = (flags & SCALE) >> 16;
    if flags & !(SIGN | SCALE) != 0 || scale > 28 {
        return Err(argument("invalid Decimal flags").into());
    }
    let value = Decimal {
        coefficient: u128::from(input_words[0] as u32)
            | (u128::from(input_words[1] as u32) << 32)
            | (u128::from(input_words[2] as u32) << 64),
        scale,
        negative: flags & SIGN != 0,
    };
    vm.decimal_charge(4)?;
    vm.decimal_write(&args[0], value)?;
    Ok(None)
}

fn get_bits(vm: &mut Runtime, e: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    let trying = e.name == "TryGetBits";
    let mut parameters = vec![decimal(), Shape::Span(8, true)];
    if trying {
        parameters.push(output(scalar(TypeSig::I4)));
    }
    if !signature(
        vm,
        e,
        args,
        false,
        &parameters,
        &scalar(if trying { TypeSig::Bool } else { TypeSig::I4 }),
    ) {
        return Err(unsupported(e));
    }
    let value = vm.decimal_operand(&args[0])?;
    let destination = view(vm, &args[1], 8, true)?;
    let out = if trying {
        Some(out_ref(vm, &args[2], false)?)
    } else {
        None
    };
    vm.decimal_charge(4)?;
    if destination.len < 4 {
        if let Some(out) = out {
            vm.write_byref(&out, Value::I32(0))?;
            return Ok(Some(Value::I32(0)));
        }
        return Err(vm.completion_parameter_error("System.ArgumentException", "destination"));
    }
    write(vm, &destination, &value.bits())?;
    if let Some(out) = out {
        vm.write_byref(&out, Value::I32(4))?;
    }
    Ok(Some(Value::I32(if trying { 1 } else { 4 })))
}

fn parse(vm: &mut Runtime, e: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    let trying = e.name == "TryParse";
    let result = if trying {
        scalar(TypeSig::Bool)
    } else {
        decimal()
    };
    let mut selected = None;
    for element in [3, 5] {
        for form in 0..3 {
            if !trying && form == 0 {
                continue;
            }
            let mut parameters = vec![Shape::Span(element, false)];
            if form == 2 {
                parameters.push(Shape::Named("System.Globalization.NumberStyles", true));
            }
            if form != 0 {
                parameters.push(provider());
            }
            if trying {
                parameters.push(output(decimal()));
            }
            if signature(vm, e, args, false, &parameters, &result) {
                selected = Some((element, form));
            }
        }
    }
    let Some((element, form)) = selected else {
        return Err(unsupported(e));
    };
    let styles = if form == 2 { args[1].as_i32()? } else { 111 };
    let styles = validate_styles(vm, styles, element == 5)?;
    if form != 0 {
        vm.decimal_provider(&args[if form == 2 { 2 } else { 1 }])?;
    }
    let input = view(vm, &args[0], element, false)?;
    let out = if trying {
        Some(out_ref(vm, args.last().unwrap(), true)?)
    } else {
        None
    };
    vm.decimal_charge(input.len)?;
    let parsed = parse_text(vm, &input).and_then(|text| decimal_parse(&text, styles));
    if let Some(out) = out {
        let (success, value) = match parsed {
            Ok(value) => (true, value),
            Err(Error::Managed { type_name, .. })
                if matches!(
                    type_name.as_str(),
                    "System.FormatException" | "System.OverflowException"
                ) =>
            {
                (false, Decimal::ZERO)
            }
            Err(error) => return Err(error.into()),
        };
        let result = vm.decimal_value(value);
        vm.write_byref(&out, result)?;
        Ok(Some(Value::I32(i32::from(success))))
    } else {
        Ok(Some(vm.decimal_value(parsed?)))
    }
}

fn try_format(vm: &mut Runtime, e: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    let mut selected = None;
    for element in [3, 5] {
        let parameters = [
            Shape::Span(element, true),
            output(scalar(TypeSig::I4)),
            Shape::Span(3, false),
            provider(),
        ];
        if signature(vm, e, args, true, &parameters, &scalar(TypeSig::Bool)) {
            selected = Some(element);
        }
    }
    let Some(element) = selected else {
        return Err(unsupported(e));
    };
    let value = vm.decimal_operand(&args[0])?;
    let format = view(vm, &args[3], 3, false)?;
    let destination = view(vm, &args[1], element, true)?;
    let out = out_ref(vm, &args[2], false)?;
    vm.decimal_charge(format.len)?;
    let pattern = format_text(vm, &format)?;
    let text = vm.decimal_format_output(value, &pattern, &args[4], element == 5,
        globalization::NumberFormatTarget::Span(destination.len))?;
    let success = text.is_some();
    let written = if let Some(text) = text {
        let mut units = Vec::new();
        units.try_reserve_exact(text.len())
            .map_err(|_| managed("System.OutOfMemoryException", "Decimal formatted output"))?;
        units.extend(text.into_iter().map(i32::from));
        write(vm, &destination, &units)?;
        units.len() as i32
    } else { 0 };
    vm.write_byref(
        &out,
        Value::I32(written),
    )?;
    Ok(Some(Value::I32(i32::from(success))))
}

pub(super) fn interface_method(owner: &str, method: &ExternalMethod) -> bool {
    if method.name != "TryFormat" {
        return true;
    }
    let expected = match owner {
        "System.ISpanFormattable" => TypeSig::Char,
        "System.IUtf8SpanFormattable" => TypeSig::U1,
        _ => return false,
    };
    matches!(method.signature.params.first(), Some(TypeSig::GenericInst { args, .. }) if args == &[expected])
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> Option<VmResult<Option<Value>>> {
    let span_parameter = e
        .signature
        .params
        .iter()
        .any(|parameter| matches!(parameter, TypeSig::GenericInst { .. }));
    let operation = match e.name.as_str() {
        ".ctor" if span_parameter => construct,
        "GetBits" if span_parameter => get_bits,
        "TryGetBits" => get_bits,
        "Parse" | "TryParse" if span_parameter => parse,
        "TryFormat" => try_format,
        _ => return None,
    };
    Some(operation(vm, e, args))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(vm: &mut Runtime) -> usize {
        vm.load_assembly(include_bytes!(
            "../../../tests/fixtures/DecimalSpanFixture.dll"
        ))
        .unwrap()
    }

    fn external(
        vm: &mut Runtime,
        assembly: usize,
        name: &str,
        parameters: usize,
        element: u32,
    ) -> ExternalMethod {
        let tokens: Vec<_> = vm
            .assembly(assembly)
            .unwrap()
            .member_refs
            .iter()
            .filter(|m| m.name == name)
            .map(|m| m.token)
            .collect();
        tokens.into_iter().find_map(|token| {
            let CallTarget::External(method) = vm.resolve_method(assembly, token, &[], &[]).ok()? else { return None; };
            if vm.base_type_name(&method.owner).ok().as_deref() != Some(NAME)
                || method.signature.params.len() != parameters { return None; }
            let expected = if element == 3 { TypeSig::Char } else { TypeSig::I4 };
            let at = usize::from(name == "TryGetBits");
            if matches!(method.signature.params.get(at), Some(TypeSig::GenericInst { args, .. }) if args == &[expected]) {
                Some(method)
            } else { None }
        }).unwrap()
    }

    fn span(vm: &mut Runtime, array: Value, element: u32, writable: bool) -> Value {
        let mut ty = vm.builtin_type(if writable {
            "System.Span`1"
        } else {
            "System.ReadOnlySpan`1"
        });
        ty.generic_args = vec![TypeHandle::builtin(element)];
        vm.span_from_array(&ty, array, 0, None).unwrap()
    }

    fn invalid_result(result: VmResult<Option<Value>>) {
        assert!(
            matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
            "{result:?}"
        );
    }

    #[test]
    fn platform_decimal_span_invalid_out_refs_do_not_mutate_destination() {
        let mut vm = Runtime::new();
        let assembly = fixture(&mut vm);
        let bits = external(&mut vm, assembly, "TryGetBits", 3, 8);
        let format = external(&mut vm, assembly, "TryFormat", 4, 3);
        let raw = vm
            .make_array(TypeHandle::builtin(8), vec![Value::I32(91); 4])
            .unwrap();
        let chars = vm
            .make_array(TypeHandle::builtin(3), vec![Value::I32(35); 8])
            .unwrap();
        let raw_span = span(&mut vm, Value::Object(raw), 8, true);
        let char_span = span(&mut vm, Value::Object(chars), 3, true);
        let empty_format = span(&mut vm, Value::Null, 3, false);
        let value = vm.decimal_value(Decimal::from_integer(123));
        let text = vm.string("x").unwrap();
        let readonly = field(&TypeHandle::builtin(8), 0x0400_ff01);
        vm.statics.insert(readonly.clone(), Value::I32(91));
        let root = field(&TypeHandle::builtin(8), 0x0400_ff02);
        let member = field(&TypeHandle::builtin(8), 0x0400_ff03);
        let mut record = StructValue::new(TypeHandle::builtin(8));
        record.fields.insert(member.clone(), Value::I32(91));
        vm.statics
            .insert(root.clone(), Value::Struct(Box::new(record)));
        let wrong = vm
            .make_array(TypeHandle::builtin(10), vec![Value::I64(91)])
            .unwrap();
        let outputs = [
            ManagedByRef::StringElement {
                string: text,
                index: 0,
            },
            ManagedByRef::Static(readonly.clone()),
            ManagedByRef::StructField {
                parent: Box::new(ManagedByRef::Static(root.clone())),
                field: member,
            },
            ManagedByRef::ArrayElement {
                array: wrong,
                index: 0,
            },
            ManagedByRef::ArrayElement {
                array: raw,
                index: 4,
            },
            ManagedByRef::Local {
                frame: u64::MAX,
                index: 0,
            },
        ];
        for out in outputs {
            let before = vm.heap.stats();
            invalid_result(get_bits(
                &mut vm,
                &bits,
                &[value.clone(), raw_span.clone(), Value::ByRef(out.clone())],
            ));
            invalid_result(try_format(
                &mut vm,
                &format,
                &[
                    value.clone(),
                    char_span.clone(),
                    Value::ByRef(out),
                    empty_format.clone(),
                    Value::Null,
                ],
            ));
            assert_eq!(
                vm.array_elements(&Value::Object(raw)).unwrap(),
                vec![Value::I32(91); 4]
            );
            assert_eq!(
                vm.array_elements(&Value::Object(chars)).unwrap(),
                vec![Value::I32(35); 8]
            );
            assert_eq!(vm.heap.stats(), before);
        }
        let out = Value::ByRef(ManagedByRef::ArrayElement {
            array: raw,
            index: 1,
        });
        assert_eq!(
            get_bits(&mut vm, &bits, &[value, raw_span, out]).unwrap(),
            Some(Value::I32(1))
        );
        assert_eq!(
            vm.array_elements(&Value::Object(raw)).unwrap(),
            vec![Value::I32(123), Value::I32(4), Value::I32(0), Value::I32(0)]
        );
        assert_eq!(
            vm.read_byref(&ManagedByRef::Static(readonly)).unwrap(),
            Value::I32(91)
        );
        assert_eq!(vm.get_string(text).unwrap(), "x");
    }

    #[test]
    fn platform_decimal_span_forged_signatures_and_bounds_are_atomic() {
        let mut vm = Runtime::new();
        let assembly = fixture(&mut vm);
        let method = external(&mut vm, assembly, "TryGetBits", 3, 8);
        let raw = vm
            .make_array(TypeHandle::builtin(8), vec![Value::I32(91); 5])
            .unwrap();
        let destination = span(&mut vm, Value::Object(raw), 8, true);
        let value = vm.decimal_value(Decimal::from_integer(123));
        let out = Value::ByRef(ManagedByRef::ArrayElement {
            array: raw,
            index: 4,
        });
        let arguments = [value, destination.clone(), out];
        let mut mutations = Vec::new();
        let mut bad = method.clone();
        bad.signature.return_type = TypeSig::I4;
        mutations.push(bad);
        let mut bad = method.clone();
        bad.signature.has_this = true;
        mutations.push(bad);
        let mut bad = method.clone();
        bad.signature.explicit_this = true;
        mutations.push(bad);
        let mut bad = method.clone();
        bad.signature.calling_convention = 5;
        mutations.push(bad);
        let mut bad = method.clone();
        bad.signature.sentinel = Some(1);
        mutations.push(bad);
        let mut bad = method.clone();
        bad.signature.generic_arity = 1;
        mutations.push(bad);
        let mut bad = method.clone();
        bad.method_args.push(TypeHandle::builtin(8));
        mutations.push(bad);
        let mut bad = method.clone();
        bad.owner.generic_args.push(TypeHandle::builtin(8));
        mutations.push(bad);
        let mut bad = method.clone();
        bad.signature.params[2] = TypeSig::I4;
        mutations.push(bad);
        let mut bad = method.clone();
        if let TypeSig::GenericInst { is_value_type, .. } = &mut bad.signature.params[1] {
            *is_value_type = false;
        }
        mutations.push(bad);
        let mut bad = method.clone();
        if let TypeSig::GenericInst { args, .. } = &mut bad.signature.params[1] {
            args[0] = TypeSig::U4;
        }
        mutations.push(bad);
        for bad in mutations {
            let result = get_bits(&mut vm, &bad, &arguments);
            assert!(
                matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
                "{result:?}"
            );
            assert_eq!(
                vm.array_elements(&Value::Object(raw)).unwrap(),
                vec![Value::I32(91); 5]
            );
        }
        let Value::Struct(mut forged) = destination else {
            panic!("span shape");
        };
        forged
            .fields
            .insert(field(&forged.ty, 0xfb00_0403), Value::I32(i32::MAX));
        let mut bad_arguments = arguments.clone();
        bad_arguments[1] = Value::Struct(forged);
        invalid_result(get_bits(&mut vm, &method, &bad_arguments));
        assert_eq!(
            vm.array_elements(&Value::Object(raw)).unwrap(),
            vec![Value::I32(91); 5]
        );
        let result = get_bits(&mut vm, &method, &arguments[..2]);
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        let format = external(&mut vm, assembly, "TryFormat", 4, 3);
        let decimal_type = vm.builtin_type(NAME);
        for owner in [
            "System.Object",
            "System.ValueType",
            "System.IFormattable",
            "System.IUtf8SpanFormattable",
        ] {
            let mut forged = format.clone();
            forged.owner = vm.builtin_type(owner);
            assert!(vm
                .decimal_virtual_target(&CallTarget::External(forged.clone()), &decimal_type)
                .unwrap()
                .is_none());
            assert!(vm.decimal_virtual_call(&forged, &arguments[..1]).is_none());
        }
        let mut valid_interface = format;
        valid_interface.owner = vm.builtin_type("System.ISpanFormattable");
        assert!(vm
            .decimal_virtual_target(&CallTarget::External(valid_interface), &decimal_type)
            .unwrap()
            .is_some());
    }
}
