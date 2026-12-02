//! Scalar numeric formatting through the managed NumberFormatInfo contract.
use super::*;
use crate::runtime::globalization::NumberFormatTarget;

fn formatted(vm: &mut Runtime, input: &Value, owner: &str, pattern: &str, provider: &Value, utf8: bool, target: NumberFormatTarget) -> VmResult<Option<Vec<u16>>> {
    let input = vm.deref(input)?;
    let input = if let Value::Object(object) = &input {
        match vm.heap.get(*object)? {
            ObjectData::Boxed { ty, value } if ty.is_builtin() && ty.generic_args.is_empty() && vm.base_type_name(ty)? == owner => value.clone(),
            _ => return Err(invalid("numeric formatting requires the declared receiver type").into()),
        }
    } else { input };
    let source = operations::source(vm, &input, owner)?;
    if let Source::Float(number) = source {
        return vm.format_float_provider_output(number, owner == "System.Single", pattern, provider, utf8, target,
            |vm, count| charge(vm, count).map_err(Into::into));
    }
    let (signed, width) = operations::primitive_shape(owner).ok_or_else(|| invalid("integer format owner"))?;
    let mut number = match source {
        Source::Signed(n) => Number { kind: Kind::Signed, bits: n as u128 },
        Source::Unsigned(n) => Number { kind: Kind::Unsigned, bits: n },
        _ => return Err(invalid("integer format payload").into()),
    };
    if signed && number.signed() < 0 && matches!(pattern.as_bytes().first(), Some(b'X' | b'x' | b'B' | b'b')) {
        number.kind = Kind::Unsigned;
        number.bits &= (1u128 << width) - 1;
    }
    text::format_provider(vm, number, pattern, provider, utf8, target)
}

pub(super) fn call(vm: &mut Runtime, e: &ExternalMethod, args: &[Value], owner: &str) -> Option<VmResult<Option<Value>>> {
    if e.signature.has_this && ((owner == "System.IFormattable" && e.name == "ToString")
        || matches!(owner, "System.ISpanFormattable" | "System.IUtf8SpanFormattable") && e.name == "TryFormat") {
        let actual = vm.value_type(args.first()?).ok()?;
        let name = vm.base_type_name(&actual).ok()?;
        if actual.is_builtin() && actual.generic_args.is_empty() && name != "System.Char"
            && (operations::primitive_shape(&name).is_some() || matches!(name.as_str(), "System.Single" | "System.Double")) {
            if !e.owner.generic_args.is_empty() { return Some(Err(unsupported(e))); }
            let (parameters, output) = match shape(vm, e, args) {
                Ok(Some(shape)) => shape,
                Ok(None) => return Some(Err(unsupported(e))),
                Err(error) => return Some(Err(error.into())),
            };
            let valid = if owner == "System.IFormattable" {
                output == "System.String" && parameters == ["System.String", "System.IFormatProvider"]
            } else {
                let destination = if owner == "System.ISpanFormattable" { "System.Span`1[System.Char]" } else { "System.Span`1[System.Byte]" };
                output == "System.Boolean" && parameters == [destination, "System.Int32&", "System.ReadOnlySpan`1[System.Char]", "System.IFormatProvider"]
            };
            if !valid { return Some(Err(unsupported(e))); }
            let mut forwarded = e.clone();
            forwarded.owner = actual;
            return call(vm, &forwarded, args, &name);
        }
    }
    if owner == "System.Char" || !(operations::primitive_shape(owner).is_some() || matches!(owner, "System.Single" | "System.Double"))
        || !matches!(e.name.as_str(), "ToString" | "TryFormat") { return None; }
    Some((|| {
        let Some((p, result)) = shape(vm, e, args)? else { return Err(unsupported(e)); };
        if !e.signature.has_this || !e.owner.generic_args.is_empty() || !e.method_args.is_empty() { return Err(unsupported(e)); }
        if e.name == "ToString" && result == "System.String" {
            let (format, provider) = match p.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
                [] => (None, &Value::Null),
                ["System.String"] => (Some(&args[1]), &Value::Null),
                ["System.IFormatProvider"] => (None, &args[1]),
                ["System.String", "System.IFormatProvider"] => (Some(&args[1]), &args[2]),
                _ => return Err(unsupported(e)),
            };
            let pattern = match format { None | Some(Value::Null) => String::new(), Some(value) => text::format_arg(vm, value, false)? };
            charge(vm, pattern.len() + 1)?;
            let output = formatted(vm, &args[0], owner, &pattern, provider, false, NumberFormatTarget::String)?
                .ok_or_else(|| invalid("numeric String result was truncated"))?;
            return Ok(Some(Value::Object(vm.string_utf16(output)?)));
        }
        if e.name == "TryFormat" && result == "System.Boolean" && p.len() == 4
            && p[1..] == ["System.Int32&", "System.ReadOnlySpan`1[System.Char]", "System.IFormatProvider"] {
            let element = match p[0].as_str() { "System.Span`1[System.Char]" => 3, "System.Span`1[System.Byte]" => 5, _ => return Err(unsupported(e)) };
            let destination = text::view(vm, &args[1], element, true)?;
            let out = output_ref(vm, &args[2], None)?;
            let pattern = text::format_arg(vm, &args[3], true)?;
            let output = formatted(vm, &args[0], owner, &pattern, &args[4], element == 5, NumberFormatTarget::Span(destination.length))?;
            let success = output.is_some();
            let written = if let Some(output) = output {
                text::write(vm, &destination, &output)?;
                i32::try_from(output.len()).map_err(|_| overflow())?
            } else { 0 };
            vm.write_byref(&out, Value::I32(written))?;
            return Ok(Some(Value::I32(i32::from(success))));
        }
        Err(unsupported(e))
    })())
}
