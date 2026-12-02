//! Exact Decimal, managed spans and selected static parsing interfaces.
use super::*;

enum Shape {
    Scalar(TypeSig),
    Named(&'static str, bool),
    Span(u32, bool),
    ByRef(Box<Shape>),
}
fn scalar(value: TypeSig) -> Shape {
    Shape::Scalar(value)
}
fn integer() -> Shape {
    Shape::Named(NAME, true)
}
fn decimal() -> Shape {
    Shape::Named("System.Decimal", true)
}
fn provider() -> Shape {
    Shape::Named("System.IFormatProvider", false)
}
fn output(value: Shape) -> Shape {
    Shape::ByRef(Box::new(value))
}

pub(super) fn static_owner(vm: &Runtime, e: &ExternalMethod, owner: &str) -> bool {
    e.owner.is_builtin()
        && !e.signature.has_this
        && matches!(
            owner,
            "System.IParsable`1"
                | "System.ISpanParsable`1"
                | "System.IUtf8SpanParsable`1"
                | "System.Numerics.INumberBase`1"
        )
        && e.owner.generic_args.len() == 1
        && e.owner.generic_args[0].is_builtin()
        && e.owner.generic_args[0].generic_args.is_empty()
        && vm.base_type_name(&e.owner.generic_args[0]).ok().as_deref() == Some(NAME)
}

fn matches_shape(vm: &mut Runtime, e: &ExternalMethod, actual: &TypeSig, expected: &Shape) -> bool {
    match (actual, expected) {
        (actual, Shape::Scalar(expected)) => actual == expected,
        (TypeSig::ByRef(actual), Shape::ByRef(expected)) => matches_shape(vm, e, actual, expected),
        (
            TypeSig::Class(_) | TypeSig::ValueType(_) | TypeSig::Var(_),
            Shape::Named(name, value_type),
        ) => {
            let marker = matches!(actual, TypeSig::ValueType(_)) == *value_type
                || matches!(actual, TypeSig::Var(0))
                    && *name == NAME
                    && vm
                        .base_type_name(&e.owner)
                        .ok()
                        .is_some_and(|owner| static_owner(vm, e, &owner));
            marker
                && vm
                    .resolve_sig(e.assembly, actual, &e.owner.generic_args, &e.method_args)
                    .ok()
                    .is_some_and(|ty| {
                        ty.is_builtin()
                            && ty.generic_args.is_empty()
                            && vm.base_type_name(&ty).ok().as_deref() == Some(*name)
                    })
        }
        (
            TypeSig::GenericInst {
                is_value_type: true,
                args,
                ..
            },
            Shape::Span(element, writable),
        ) => {
            let sig = match element {
                3 => TypeSig::Char,
                5 => TypeSig::U1,
                _ => return false,
            };
            args == &[sig]
                && vm
                    .resolve_sig(e.assembly, actual, &e.owner.generic_args, &e.method_args)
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
    count: usize,
    instance: bool,
    parameters: &[Shape],
    result: Shape,
) -> bool {
    let owner = vm.base_type_name(&e.owner).unwrap_or_default();
    let s = &e.signature;
    (e.owner.generic_args.is_empty() || static_owner(vm, e, &owner))
        && e.method_args.is_empty()
        && s.generic_arity == 0
        && s.has_this == instance
        && !s.explicit_this
        && s.calling_convention == 0
        && s.sentinel.is_none()
        && s.params.len() == parameters.len()
        && count == parameters.len() + usize::from(instance)
        && s.params
            .iter()
            .zip(parameters)
            .all(|(actual, expected)| matches_shape(vm, e, actual, expected))
        && matches_shape(vm, e, &s.return_type, &result)
}

pub(super) struct View {
    pub(super) span: Value,
    pub(super) length: usize,
    pub(super) element: u32,
}

pub(super) fn view(vm: &Runtime, value: &Value, element: u32, writable: bool) -> Result<View> {
    let (ty, owner, start, length) = vm.span_parts(value)?;
    if !ty.is_builtin()
        || ty.generic_args != [TypeHandle::builtin(element)]
        || vm.base_type_name(&ty)?
            != if writable {
                "System.Span`1"
            } else {
                "System.ReadOnlySpan`1"
            }
    {
        return Err(invalid("incorrect BigInteger span type or bounds"));
    }
    vm.span_validate(value)?;
    Ok(View {
        span: vm.span_view(&ty, owner, start, length),
        length: length as usize,
        element,
    })
}

pub(super) fn units(vm: &Runtime, input: &View, work: &mut Work) -> Result<Vec<u16>> {
    work.charge(input.length)?;
    let mut result = Vec::new();
    result
        .try_reserve_exact(input.length)
        .map_err(|_| memory())?;
    for slot in vm.span_elements(&input.span)?.1 {
        let word = slot.as_i32()?;
        result.push(if input.element == 5 {
            u16::from(word as u8)
        } else {
            word as u16
        });
    }
    Ok(result)
}

fn string_units(vm: &Runtime, value: &Value, work: &mut Work) -> Result<Vec<u16>> {
    let owner = vm.deref(value)?;
    let ObjectData::String(text) = vm.heap.get(owner.as_object()?)? else {
        return Err(invalid("BigInteger text requires a string"));
    };
    work.charge(text.len())?;
    let mut result = Vec::new();
    result.try_reserve_exact(text.len()).map_err(|_| memory())?;
    result.extend_from_slice(text);
    Ok(result)
}

pub(super) fn write(
    vm: &mut Runtime,
    destination: &View,
    values: impl ExactSizeIterator<Item = i32>,
) -> Result<()> {
    if values.len() > destination.length {
        return Err(invalid("BigInteger span write exceeds bounds"));
    }
    let values = values.map(Value::I32).collect::<Vec<_>>();
    vm.span_write_values(&destination.span, 0, &values)
}

pub(super) fn out_ref(
    vm: &mut Runtime,
    value: &Value,
    integer_output: bool,
) -> Result<ManagedByRef> {
    let Value::ByRef(address) = value else {
        return Err(invalid("BigInteger output must be a managed reference"));
    };
    let expected = if integer_output {
        vm.builtin_type(NAME)
    } else {
        TypeHandle::builtin(8)
    };
    vm.validate_memory_view_output(address, Some(&expected))?;
    let mut root = address;
    while let ManagedByRef::StructField { parent, .. } = root {
        root = parent;
    }
    if matches!(root, ManagedByRef::StringElement { .. })
        || matches!(root, ManagedByRef::Static(field) if field.owner.is_builtin())
    {
        return Err(invalid("BigInteger output reference is readonly"));
    }
    let current = vm.read_byref(address)?;
    if let ManagedByRef::ArrayElement { array, .. } = address {
        let ObjectData::Array { element_type, .. } = vm.heap.get(*array)? else {
            return Err(invalid("BigInteger output array shape"));
        };
        let valid = if integer_output {
            element_type.is_builtin()
                && element_type.generic_args.is_empty()
                && vm.base_type_name(element_type)? == NAME
        } else {
            *element_type == TypeHandle::builtin(8)
        };
        if !valid {
            return Err(invalid("BigInteger output array element identity"));
        }
    }
    if if integer_output {
        !matches!(&current, Value::Struct(record) if record.ty.is_builtin()
            && record.ty.generic_args.is_empty() && vm.base_type_name(&record.ty)? == NAME)
    } else {
        !matches!(current, Value::I32(_))
    } {
        return Err(invalid(
            "BigInteger output reference has an incorrect value type",
        ));
    }
    Ok(address.clone())
}

fn decimal_conversion(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> VmResult<Option<Value>> {
    let constructor = e.name == ".ctor";
    if signature(
        vm,
        e,
        args.len(),
        constructor,
        &[decimal()],
        if constructor {
            scalar(TypeSig::Void)
        } else {
            integer()
        },
    ) {
        let (words, negative) =
            super::super::decimal::integer_words(vm, &args[usize::from(constructor)])?;
        let mut storage = work.words(3)?;
        storage.copy_from_slice(&words);
        let value = vm.big_integer_value(
            Integer::normalized(if negative { -1 } else { 1 }, storage),
            work,
        )?;
        if constructor {
            vm.big_integer_write(&args[0], value)?;
            Ok(None)
        } else {
            Ok(Some(value))
        }
    } else if !constructor && signature(vm, e, args.len(), false, &[integer()], decimal()) {
        let value = vm.big_integer_operand(&args[0], NAME, work)?;
        if value.words.len() > 3 {
            return Err(overflow().into());
        }
        let mut words = [0; 3];
        words[..value.words.len()].copy_from_slice(&value.words);
        Ok(Some(super::super::decimal::from_integer_words(
            vm,
            words,
            value.sign < 0,
        )))
    } else {
        Err(unsupported(e))
    }
}

fn construct_bytes(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> VmResult<Option<Value>> {
    if !signature(
        vm,
        e,
        args.len(),
        true,
        &[
            Shape::Span(5, false),
            scalar(TypeSig::Bool),
            scalar(TypeSig::Bool),
        ],
        scalar(TypeSig::Void),
    ) {
        return Err(unsupported(e));
    }
    let input = view(vm, &args[1], 5, false)?;
    let unsigned = args[2].as_i32()? != 0;
    let big_endian = args[3].as_i32()? != 0;
    let bytes = units(vm, &input, work)?;
    let negative = !unsigned
        && bytes
            .get(if big_endian {
                0
            } else {
                bytes.len().saturating_sub(1)
            })
            .is_some_and(|&byte| byte & 0x80 != 0);
    let mut words = work.words(bytes.len().checked_add(3).ok_or_else(memory)? / 4)?;
    let mut carry = u16::from(negative);
    for index in 0..bytes.len() {
        let byte = bytes[if big_endian {
            bytes.len() - 1 - index
        } else {
            index
        }] as u8;
        let byte = if negative {
            let next = u16::from(!byte) + carry;
            carry = next >> 8;
            next as u8
        } else {
            byte
        };
        words[index / 4] |= u32::from(byte) << ((index % 4) * 8);
    }
    let value = vm.big_integer_value(
        Integer::normalized(if negative { -1 } else { 1 }, words),
        work,
    )?;
    vm.big_integer_write(&args[0], value)?;
    Ok(None)
}

fn try_write_bytes(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> VmResult<Option<Value>> {
    if !signature(
        vm,
        e,
        args.len(),
        true,
        &[
            Shape::Span(5, true),
            output(scalar(TypeSig::I4)),
            scalar(TypeSig::Bool),
            scalar(TypeSig::Bool),
        ],
        scalar(TypeSig::Bool),
    ) {
        return Err(unsupported(e));
    }
    let value = vm.big_integer_operand(&args[0], NAME, work)?;
    let destination = view(vm, &args[1], 5, true)?;
    let out = out_ref(vm, &args[2], false)?;
    let unsigned = args[3].as_i32()? != 0;
    let big_endian = args[4].as_i32()? != 0;
    // The public CLR wrapper zeros bytesWritten before unsigned overflow.
    vm.write_byref(&out, Value::I32(0))?;
    if value.byte_count(unsigned, work)? > destination.length {
        return Ok(Some(Value::I32(0)));
    }
    let bytes = value.to_bytes(unsigned, big_endian, work)?;
    write(vm, &destination, bytes.iter().map(|&byte| i32::from(byte)))?;
    vm.write_byref(
        &out,
        Value::I32(i32::try_from(bytes.len()).map_err(|_| overflow())?),
    )?;
    Ok(Some(Value::I32(1)))
}

#[derive(Clone, Copy)]
struct ParseShape {
    element: u32,
    styles: bool,
    provider: bool,
}

fn parse_shape(vm: &mut Runtime, e: &ExternalMethod, count: usize) -> Option<ParseShape> {
    let trying = e.name == "TryParse";
    let owner = vm.base_type_name(&e.owner).ok()?;
    for element in [0, 3, 5] {
        for form in 0..3 {
            let valid = match owner.as_str() {
                NAME => element == 3 && (trying || form != 0),
                "System.IParsable`1" => element == 0 && form == 1,
                "System.ISpanParsable`1" => element == 3 && form == 1,
                "System.IUtf8SpanParsable`1" => element == 5 && form == 1,
                "System.Numerics.INumberBase`1" => form == 2,
                _ => false,
            };
            if !valid {
                continue;
            }
            let mut parameters = vec![if element == 0 {
                scalar(TypeSig::String)
            } else {
                Shape::Span(element, false)
            }];
            if form == 2 {
                parameters.push(Shape::Named("System.Globalization.NumberStyles", true));
            }
            if form != 0 {
                parameters.push(provider());
            }
            if trying {
                parameters.push(output(integer()));
            }
            if signature(
                vm,
                e,
                count,
                false,
                &parameters,
                if trying {
                    scalar(TypeSig::Bool)
                } else {
                    integer()
                },
            ) {
                return Some(ParseShape {
                    element,
                    styles: form == 2,
                    provider: form != 0,
                });
            }
        }
    }
    None
}

fn decode_utf8(input: &[u16], work: &mut Work) -> Result<Vec<u16>> {
    work.charge(input.len())?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(input.len()).map_err(|_| memory())?;
    bytes.extend(input.iter().map(|&unit| unit as u8));
    let text = std::str::from_utf8(&bytes).map_err(|_| text::format_error())?;
    let mut units = Vec::new();
    units.try_reserve_exact(input.len()).map_err(|_| memory())?;
    units.extend(text.encode_utf16());
    Ok(units)
}

fn parse(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> VmResult<Option<Value>> {
    let Some(form) = parse_shape(vm, e, args.len()) else {
        return Err(unsupported(e));
    };
    let trying = e.name == "TryParse";
    let out = if trying {
        Some(out_ref(vm, args.last().unwrap(), true)?)
    } else {
        None
    };
    let style = if form.styles { args[1].as_i32()? } else { 7 };
    let mut decoded = None;
    // The default UTF-8 interface decodes before invoking the char API. A bad
    // byte sequence therefore wins over invalid styles and unknown providers.
    if form.element == 5 {
        let input = view(vm, &args[0], 5, false)?;
        let bytes = units(vm, &input, work)?;
        match decode_utf8(&bytes, work) {
            Ok(value) => decoded = Some(value),
            Err(Error::Managed { type_name, .. })
                if type_name == "System.FormatException" && trying =>
            {
                let value = vm.big_integer_value(Integer::zero(), work)?;
                vm.write_byref(out.as_ref().unwrap(), value)?;
                return Ok(Some(Value::I32(0)));
            }
            Err(error) => return Err(error.into()),
        }
    }
    if form.provider {
        vm.big_integer_provider(&args[if form.styles { 2 } else { 1 }])?;
    }
    let null = form.element == 0 && matches!(args[0], Value::Null);
    if null && !trying {
        return Err(vm.completion_parameter_error("System.ArgumentNullException", "value"));
    }
    if !null && !text::valid_style(style) {
        return Err(vm.completion_parameter_error("System.ArgumentException", "style"));
    }
    let parsed = if null {
        Err(text::format_error())
    } else {
        let input = if let Some(decoded) = decoded {
            decoded
        } else if form.element == 0 {
            string_units(vm, &args[0], work)?
        } else {
            let input = view(vm, &args[0], 3, false)?;
            units(vm, &input, work)?
        };
        text::parse(&input, style, work)
    };
    let (success, value) = match parsed {
        Ok(value) => (true, value),
        Err(Error::Managed { type_name, .. })
            if trying
                && matches!(
                    type_name.as_str(),
                    "System.FormatException" | "System.OverflowException"
                ) =>
        {
            (false, Integer::zero())
        }
        Err(error) => return Err(error.into()),
    };
    let value = vm.big_integer_value(value, work)?;
    if let Some(out) = out {
        vm.write_byref(&out, value)?;
        Ok(Some(Value::I32(i32::from(success))))
    } else {
        Ok(Some(value))
    }
}

fn try_format(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> VmResult<Option<Value>> {
    let owner = vm.base_type_name(&e.owner)?;
    let element = match owner.as_str() {
        NAME | "System.ISpanFormattable" => 3,
        "System.IUtf8SpanFormattable" => 5,
        _ => return Err(unsupported(e)),
    };
    if !signature(
        vm,
        e,
        args.len(),
        true,
        &[
            Shape::Span(element, true),
            output(scalar(TypeSig::I4)),
            Shape::Span(3, false),
            provider(),
        ],
        scalar(TypeSig::Bool),
    ) {
        return Err(unsupported(e));
    }
    let value = vm.big_integer_operand(&args[0], NAME, work)?;
    vm.big_integer_provider(&args[4])?;
    let destination = view(vm, &args[1], element, true)?;
    let format = view(vm, &args[3], 3, false)?;
    let out = out_ref(vm, &args[2], false)?;
    let format = units(vm, &format, work)?;
    let text = text::format(&value, &format, work)?;
    let char_count = text.encode_utf16().count();
    work.charge(char_count)?;
    let success;
    let written;
    if element == 3 {
        success = char_count <= destination.length;
        written = if success { char_count } else { 0 };
        if success {
            let mut units = Vec::new();
            units.try_reserve_exact(char_count).map_err(|_| memory())?;
            units.extend(text.encode_utf16());
            write(vm, &destination, units.iter().map(|&unit| i32::from(unit)))?;
        }
    } else {
        let scratch = destination
            .length
            .checked_add(1)
            .ok_or_else(memory)?
            .max(256);
        success = char_count <= scratch && text.len() <= destination.length;
        written = if success { text.len() } else { 0 };
        if char_count <= scratch {
            // INumberBase's default UTF-8 formatting transcodes into the
            // caller's buffer, retaining every complete prefix code point on
            // DestinationTooSmall, but resets the public bytesWritten to zero.
            let mut prefix = text.len().min(destination.length);
            while !text.is_char_boundary(prefix) {
                prefix -= 1;
            }
            write(
                vm,
                &destination,
                text.as_bytes()[..prefix]
                    .iter()
                    .map(|&byte| i32::from(byte)),
            )?;
        }
    }
    vm.write_byref(
        &out,
        Value::I32(i32::try_from(written).map_err(|_| overflow())?),
    )?;
    Ok(Some(Value::I32(i32::from(success))))
}

fn added_string_format(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> Option<VmResult<Option<Value>>> {
    if args.len() < 2 || !matches!(e.signature.params.first(), Some(TypeSig::String)) {
        return None;
    }
    let owner = vm.deref(&args[1]).ok()?;
    let ObjectData::String(format) = vm.heap.get(owner.as_object().ok()?).ok()? else {
        return None;
    };
    if !format.first().is_some_and(|&unit| {
        unit <= 127
            && matches!(
                (unit as u8).to_ascii_uppercase(),
                b'X' | b'B' | b'N' | b'F' | b'E' | b'C' | b'P'
            )
    }) {
        return None;
    }
    Some((|| {
        let format = string_units(vm, &owner, work)?;
        let parameters = if e.signature.params.len() == 1 {
            vec![scalar(TypeSig::String)]
        } else {
            vec![scalar(TypeSig::String), provider()]
        };
        if !signature(
            vm,
            e,
            args.len(),
            true,
            &parameters,
            scalar(TypeSig::String),
        ) {
            return Err(unsupported(e));
        }
        if args.len() == 3 {
            vm.big_integer_provider(&args[2])?;
        }
        let value = vm.big_integer_operand(&args[0], NAME, work)?;
        let text = text::format(&value, &format, work)?;
        Ok(Some(Value::Object(vm.string(&text)?)))
    })())
}

pub(super) fn static_target(
    vm: &mut Runtime,
    target: &CallTarget,
    constraint: &TypeHandle,
) -> Result<Option<CallTarget>> {
    let CallTarget::External(e) = target else {
        return Ok(None);
    };
    let owner = vm.base_type_name(&e.owner)?;
    if !constraint.is_builtin()
        || !constraint.generic_args.is_empty()
        || vm.base_type_name(constraint)? != NAME
        || !static_owner(vm, e, &owner)
        || e.owner.generic_args != [constraint.clone()]
        || !matches!(e.name.as_str(), "Parse" | "TryParse")
    {
        return Ok(None);
    }
    Ok(parse_shape(vm, e, e.signature.params.len()).map(|_| target.clone()))
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    work: &mut Work,
) -> Option<VmResult<Option<Value>>> {
    let owner = vm.base_type_name(&e.owner).unwrap_or_default();
    let generic = static_owner(vm, e, &owner);
    if generic {
        return if matches!(e.name.as_str(), "Parse" | "TryParse") {
            Some(parse(vm, e, args, work))
        } else {
            None
        };
    }
    let span = e
        .signature
        .params
        .iter()
        .any(|parameter| matches!(parameter, TypeSig::GenericInst { .. }));
    match e.name.as_str() {
        ".ctor" if span => Some(construct_bytes(vm, e, args, work)),
        ".ctor" | "op_Explicit"
            if e.signature
                .params
                .iter()
                .chain(std::iter::once(&e.signature.return_type))
                .any(|sig| {
                    vm.resolve_sig(e.assembly, sig, &[], &[])
                        .ok()
                        .is_some_and(|ty| {
                            ty.is_builtin()
                                && vm.base_type_name(&ty).ok().as_deref() == Some("System.Decimal")
                        })
                }) =>
        {
            Some(decimal_conversion(vm, e, args, work))
        }
        "TryWriteBytes" => Some(try_write_bytes(vm, e, args, work)),
        "Parse" | "TryParse" if span => Some(parse(vm, e, args, work)),
        "TryFormat" => Some(try_format(vm, e, args, work)),
        "ToString" => added_string_format(vm, e, args, work),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn external(
        vm: &mut Runtime,
        owner: &str,
        name: &str,
        element: u32,
        count: usize,
    ) -> ExternalMethod {
        let assembly = vm
            .load_assembly(include_bytes!(
                "../../../tests/fixtures/BigIntegerSpanFixture.dll"
            ))
            .unwrap();
        let ty = vm.builtin_type(NAME);
        let tokens: Vec<_> = vm
            .assembly(assembly)
            .unwrap()
            .member_refs
            .iter()
            .filter(|row| row.name == name)
            .map(|row| row.token)
            .collect();
        tokens.into_iter().find_map(|token| {
            let CallTarget::External(method) = vm.resolve_method(assembly, token, &[], std::slice::from_ref(&ty)).ok()? else { return None; };
            if vm.base_type_name(&method.owner).ok().as_deref() != Some(owner) || method.signature.params.len() != count { return None; }
            let expected = if element == 3 { TypeSig::Char } else { TypeSig::U1 };
            matches!(method.signature.params.first(), Some(TypeSig::GenericInst { args, .. }) if args == &[expected]).then_some(method)
        }).expect("independently compiled API reference")
    }

    fn span(vm: &mut Runtime, value: Value, element: u32, writable: bool) -> Value {
        let mut ty = vm.builtin_type(if writable {
            "System.Span`1"
        } else {
            "System.ReadOnlySpan`1"
        });
        ty.generic_args = vec![TypeHandle::builtin(element)];
        vm.span_from_array(&ty, value, 0, None).unwrap()
    }

    #[test]
    fn big_integer_span_readonly_outputs_preserve_destinations() {
        let mut vm = Runtime::new();
        let method = external(&mut vm, NAME, "TryWriteBytes", 5, 4);
        let raw = vm
            .make_array(TypeHandle::builtin(5), vec![Value::I32(91); 4])
            .unwrap();
        let target = span(&mut vm, Value::Object(raw), 5, true);
        let value = vm
            .big_integer_value(Integer::from_u64(128), &mut Work::new(None))
            .unwrap();
        let text = vm.string("x").unwrap();
        let readonly = field(&TypeHandle::builtin(8), 0x0400_faa1);
        vm.statics.insert(readonly.clone(), Value::I32(77));
        let parent = field(&TypeHandle::builtin(8), 0x0400_faa2);
        let member = field(&TypeHandle::builtin(8), 0x0400_faa3);
        let mut record = StructValue::new(TypeHandle::builtin(8));
        record.fields.insert(member.clone(), Value::I32(77));
        vm.statics
            .insert(parent.clone(), Value::Struct(Box::new(record)));
        let wrong = vm
            .make_array(TypeHandle::builtin(10), vec![Value::I64(77)])
            .unwrap();
        for address in [
            ManagedByRef::StringElement {
                string: text,
                index: 0,
            },
            ManagedByRef::Static(readonly),
            ManagedByRef::StructField {
                parent: Box::new(ManagedByRef::Static(parent)),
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
        ] {
            let result = vm
                .big_integer_call(
                    &method,
                    &[
                        value.clone(),
                        target.clone(),
                        Value::ByRef(address),
                        Value::I32(0),
                        Value::I32(0),
                    ],
                )
                .unwrap();
            assert!(
                matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
                "{result:?}"
            );
            let ObjectData::Array { elements, .. } = vm.heap.get(raw).unwrap() else {
                panic!()
            };
            assert!(elements.iter().all(|slot| matches!(slot, Value::I32(91))));
        }
    }

    #[test]
    fn big_integer_static_parse_rejects_unrelated_or_forged_slots() {
        let mut vm = Runtime::new();
        let method = external(&mut vm, "System.Numerics.INumberBase`1", "Parse", 5, 3);
        let constraint = vm.builtin_type(NAME);
        assert!(vm
            .big_integer_static_target(&CallTarget::External(method.clone()), &constraint)
            .unwrap()
            .is_some());
        let decimal = vm.builtin_type("System.Decimal");
        assert!(vm
            .big_integer_static_target(&CallTarget::External(method.clone()), &decimal)
            .unwrap()
            .is_none());
        let mut generic_constraint = constraint.clone();
        generic_constraint.generic_args = vec![TypeHandle::builtin(8)];
        assert!(vm
            .big_integer_static_target(&CallTarget::External(method.clone()), &generic_constraint)
            .unwrap()
            .is_none());
        let mut forged = Vec::new();
        let mut copy = method.clone();
        copy.name = "Abs".into();
        forged.push(copy);
        let mut copy = method.clone();
        copy.signature.return_type = TypeSig::I4;
        forged.push(copy);
        let mut copy = method.clone();
        copy.signature.has_this = true;
        forged.push(copy);
        let mut copy = method.clone();
        copy.signature.explicit_this = true;
        forged.push(copy);
        let mut copy = method.clone();
        copy.signature.sentinel = Some(1);
        forged.push(copy);
        let mut copy = method.clone();
        copy.signature.generic_arity = 1;
        forged.push(copy);
        let mut copy = method.clone();
        copy.signature.calling_convention = 5;
        forged.push(copy);
        let mut copy = method.clone();
        copy.owner.generic_args = vec![generic_constraint];
        forged.push(copy);
        let mut copy = method;
        copy.owner.generic_args = vec![decimal];
        forged.push(copy);
        for method in forged {
            assert!(vm
                .big_integer_static_target(&CallTarget::External(method), &constraint)
                .unwrap()
                .is_none());
        }
    }

    #[test]
    fn big_integer_span_large_output_and_exponent_obey_budget_before_allocation() {
        let value = Integer::from_u64(1);
        let format: Vec<_> = "D999999999".encode_utf16().collect();
        assert!(matches!(
            text::format(&value, &format, &mut Work::new(Some(1024))),
            Err(Error::ResourceLimit(_))
        ));
        let input: Vec<_> = "1e200000000".encode_utf16().collect();
        assert!(matches!(
            text::parse(&input, 0x80, &mut Work::new(Some(1024))),
            Err(Error::ResourceLimit(_))
        ));
        let value = Integer::normalized(-1, vec![1; 4096]);
        assert!(matches!(
            value.byte_count(false, &mut Work::new(Some(128))),
            Err(Error::ResourceLimit(_))
        ));
    }
}
