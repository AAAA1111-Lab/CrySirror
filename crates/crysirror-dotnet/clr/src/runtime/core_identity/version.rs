use super::*;
#[cfg(test)]
#[path = "version_output_tests.rs"]
mod output_tests;
const MAJOR: u32 = 0xfbc0_0001;
const MINOR: u32 = 0xfbc0_0002;
const BUILD: u32 = 0xfbc0_0003;
const REVISION: u32 = 0xfbc0_0004;
const CHAR_SPAN: &str = "System.Span`1[System.Char]";
const BYTE_SPAN: &str = "System.Span`1[System.Byte]";
const READ_SPAN: &str = "System.ReadOnlySpan`1[System.Char]";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct ParseError(&'static str, Option<&'static str>);
pub(super) fn parse(input: &[u16]) -> std::result::Result<[i32; 4], ParseError> {
    let components = input
        .split(|u| *u == b'.' as u16)
        .take(5)
        .collect::<Vec<_>>();
    if !(2..=4).contains(&components.len()) {
        return Err(ParseError("System.ArgumentException", Some("input")));
    }
    let mut values = [0, 0, -1, -1];
    for (index, component) in components.iter().enumerate() {
        let mut part = *component;
        // NumberStyles.Integer permits the ASCII numeric whitespace set,
        // independently of the process culture or Unicode White_Space.
        let space = |v: &u16| matches!(*v, 9..=13 | 32);
        while part.first().is_some_and(space) {
            part = &part[1..];
        }
        while part.last().is_some_and(|v| *v == 0) {
            part = &part[..part.len() - 1];
        }
        while part.last().is_some_and(space) {
            part = &part[..part.len() - 1];
        }
        let negative = part.first() == Some(&(b'-' as u16));
        if part
            .first()
            .is_some_and(|v| *v == b'+' as u16 || *v == b'-' as u16)
        {
            part = &part[1..];
        }
        if part.is_empty() || part.iter().any(|u| !(48..=57).contains(u)) {
            return Err(ParseError("System.FormatException", None));
        }
        let mut number = 0u32;
        for unit in part {
            number = number
                .checked_mul(10)
                .and_then(|v| v.checked_add(u32::from(*unit) - 48))
                .filter(|v| *v <= i32::MAX as u32 + u32::from(negative))
                .ok_or(ParseError("System.OverflowException", None))?;
        }
        if negative && number != 0 {
            return Err(ParseError(
                "System.ArgumentOutOfRangeException",
                Some(match index {
                    2 => "build",
                    3 => "revision",
                    _ => "input",
                }),
            ));
        }
        values[index] = number as i32;
    }
    Ok(values)
}
pub(super) fn parts(vm: &Runtime, value: &Value) -> Result<[i32; 4]> {
    let mut values = [0, 0, -1, -1];
    for (index, key) in [MAJOR, MINOR, BUILD, REVISION].into_iter().enumerate() {
        if let value @ Value::I32(_) = get(vm, value, key)? {
            values[index] = value.as_i32()?;
        }
    }
    Ok(values)
}
pub(super) fn make(vm: &mut Runtime, values: [i32; 4]) -> Result<Value> {
    new(vm, VERSION, &fields(values))
}
fn fields(values: [i32; 4]) -> [(u32, Value); 4] {
    [
        (MAJOR, Value::I32(values[0])),
        (MINOR, Value::I32(values[1])),
        (BUILD, Value::I32(values[2])),
        (REVISION, Value::I32(values[3])),
    ]
}
pub(super) fn hash(values: [i32; 4]) -> i32 {
    ((values[0] & 15) << 28)
        | ((values[1] & 255) << 20)
        | ((values[2] & 255) << 12)
        | (values[3] & 4095)
}
fn count(values: [i32; 4]) -> i32 {
    if values[2] < 0 {
        2
    } else if values[3] < 0 {
        3
    } else {
        4
    }
}
pub(super) fn format(values: [i32; 4], count: i32) -> String {
    values
        .iter()
        .take(count as usize)
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(".")
}
fn formatted(vm: &mut Runtime, values: [i32; 4], n: i32) -> VmResult<String> {
    if n < 0 || n > count(values) {
        return Err(argument(vm, "System.ArgumentException", Some("fieldCount")));
    }
    Ok(format(values, n))
}
fn parsed(vm: &mut Runtime, input: &Value, span: bool, parameter: &str) -> VmResult<[i32; 4]> {
    if !span && matches!(input, Value::Null) {
        return Err(argument(
            vm,
            "System.ArgumentNullException",
            Some(parameter),
        ));
    }
    let input = if span {
        vm.span_char_text(input)?
    } else {
        vm.string_value(input)?
    };
    work(vm, input.len())?;
    parse(&input).map_err(|ParseError(kind, param)| argument(vm, kind, param))
}
fn comparison(vm: &Runtime, left: &Value, right: &Value) -> Result<i32> {
    if matches!(left, Value::Null) || matches!(right, Value::Null) {
        return Ok((!matches!(left, Value::Null)).cmp(&!matches!(right, Value::Null)) as i32);
    }
    Ok(parts(vm, left)?.cmp(&parts(vm, right)?) as i32)
}
fn write_format(
    vm: &mut Runtime,
    destination: &Value,
    written: &Value,
    string: &str,
    byte: bool,
) -> VmResult<Option<Value>> {
    let Value::ByRef(output) = written else {
        return Err(invalid("TryFormat output must be byref").into());
    };
    vm.validate_memory_view_output(output, Some(&TypeHandle::builtin(8)))?;
    let (ty, _, _, length) = vm.span_parts(destination)?;
    if vm.base_type_name(&ty)? != "System.Span`1"
        || ty.generic_args != [TypeHandle::builtin(if byte { 5 } else { 3 })]
    {
        return Err(invalid("Version output span element type").into());
    }
    // Version writes each separator and complete numeric component in order.
    // A short destination preserves the completed prefix, while charsWritten
    // is reset to zero. Each integer component itself is all-or-nothing.
    let mut values = Vec::new();
    for (index, component) in string.split('.').enumerate() {
        if index != 0 {
            if values.len() == length as usize {
                break;
            }
            values.push(Value::I32(i32::from(b'.')));
        }
        if component.len() > length as usize - values.len() {
            break;
        }
        values.extend(component.bytes().map(|unit| Value::I32(i32::from(unit))));
    }
    let success = values.len() == string.len();
    vm.span_write_values(destination, 0, &values)?;
    vm.write_byref(
        output,
        Value::I32(if success { string.len() as i32 } else { 0 }),
    )?;
    Ok(Some(Value::I32(i32::from(success))))
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
    p: &[&str],
    r: &str,
) -> VmResult<Option<Value>> {
    if e.signature.has_this {
        let receiver = &args[0];
        if e.name == ".ctor" && owner == VERSION && r == VOID {
            let values = if p.is_empty() {
                [0, 0, -1, -1]
            } else if p == [STRING] {
                parsed(vm, &args[1], false, "input")?
            } else if (2..=4).contains(&p.len()) && p.iter().all(|v| *v == INT) {
                let mut values = [0, 0, -1, -1];
                for (index, value) in args[1..].iter().enumerate() {
                    values[index] = value.as_i32()?;
                    if values[index] < 0 {
                        return Err(argument(
                            vm,
                            "System.ArgumentOutOfRangeException",
                            Some(["major", "minor", "build", "revision"][index]),
                        ));
                    }
                }
                values
            } else {
                return Err(unsupported(e));
            };
            put(vm, receiver, &fields(values))?;
            return Ok(None);
        }
        let values = parts(vm, receiver)?;
        if owner == VERSION {
            let index = match e.name.as_str() {
                "get_Major" => Some(0),
                "get_Minor" => Some(1),
                "get_Build" => Some(2),
                "get_Revision" => Some(3),
                _ => None,
            };
            if let Some(index) = index {
                if p.is_empty() && r == INT {
                    return Ok(Some(Value::I32(values[index])));
                }
                return Err(unsupported(e));
            }
            if p.is_empty() && r == "System.Int16" {
                match e.name.as_str() {
                    "get_MajorRevision" => {
                        return Ok(Some(Value::I32((values[3] >> 16) as i16 as i32)))
                    }
                    "get_MinorRevision" => return Ok(Some(Value::I32(values[3] as i16 as i32))),
                    _ => {}
                }
            }
        }
        match e.name.as_str() {
            "Clone"
                if matches!(owner, VERSION | "System.ICloneable")
                    && p.is_empty()
                    && r == OBJECT =>
            {
                return Ok(Some(make(vm, values)?))
            }
            "GetHashCode" if matches!(owner, VERSION | OBJECT) && p.is_empty() && r == INT => {
                return Ok(Some(Value::I32(hash(values))))
            }
            "Equals"
                if (matches!(owner, VERSION | OBJECT) && p == [OBJECT]
                    || matches!(owner, VERSION | "System.IEquatable`1") && p == [VERSION])
                    && r == BOOL =>
            {
                return Ok(Some(Value::I32(i32::from(
                    actual(vm, &args[1]).as_deref() == Some(VERSION)
                        && values == parts(vm, &args[1])?,
                ))))
            }
            "CompareTo"
                if (matches!(owner, VERSION | "System.IComparable") && p == [OBJECT]
                    || matches!(owner, VERSION | "System.IComparable`1") && p == [VERSION])
                    && r == INT =>
            {
                if !matches!(args[1], Value::Null)
                    && actual(vm, &args[1]).as_deref() != Some(VERSION)
                {
                    return Err(argument(vm, "System.ArgumentException", Some("version")));
                }
                return Ok(Some(Value::I32(comparison(vm, receiver, &args[1])?)));
            }
            "ToString"
                if r == STRING
                    && (matches!(owner, VERSION | OBJECT) && p.is_empty()
                        || owner == VERSION && p == [INT]
                        || owner == "System.IFormattable"
                            && p == [STRING, "System.IFormatProvider"]) =>
            {
                let n = if p == [INT] {
                    args[1].as_i32()?
                } else {
                    count(values)
                };
                let value = formatted(vm, values, n)?;
                return Ok(Some(text(vm, &value)?));
            }
            "TryFormat" if r == BOOL => {
                let direct = owner == VERSION
                    && (p == [CHAR_SPAN, "System.Int32&"]
                        || p == [BYTE_SPAN, "System.Int32&"]
                        || p == [CHAR_SPAN, INT, "System.Int32&"]
                        || p == [BYTE_SPAN, INT, "System.Int32&"]);
                let interface = (owner == "System.ISpanFormattable"
                    && p == [
                        CHAR_SPAN,
                        "System.Int32&",
                        READ_SPAN,
                        "System.IFormatProvider",
                    ])
                    || (owner == "System.IUtf8SpanFormattable"
                        && p == [
                            BYTE_SPAN,
                            "System.Int32&",
                            READ_SPAN,
                            "System.IFormatProvider",
                        ]);
                if direct || interface {
                    let selected = direct && p.len() == 3;
                    let n = if selected {
                        args[2].as_i32()?
                    } else {
                        count(values)
                    };
                    let value = formatted(vm, values, n)?;
                    return write_format(
                        vm,
                        &args[1],
                        &args[if selected { 3 } else { 2 }],
                        &value,
                        p[0] == BYTE_SPAN,
                    );
                }
            }
            _ => {}
        }
    } else if owner == VERSION {
        if e.name == "Parse" && r == VERSION && (p == [STRING] || p == [READ_SPAN]) {
            let values = parsed(vm, &args[0], p[0] == READ_SPAN, "input")?;
            return Ok(Some(make(vm, values)?));
        }
        if e.name == "TryParse"
            && r == BOOL
            && (p == [STRING, "System.Version&"] || p == [READ_SPAN, "System.Version&"])
        {
            let Value::ByRef(output) = &args[1] else {
                return Err(invalid("Version.TryParse requires byref").into());
            };
            let parsed = if matches!(args[0], Value::Null) {
                None
            } else {
                let input = if p[0] == READ_SPAN {
                    vm.span_char_text(&args[0])?
                } else {
                    vm.string_value(&args[0])?
                };
                work(vm, input.len())?;
                parse(&input).ok()
            };
            let success = parsed.is_some();
            let value = if let Some(value) = parsed {
                make(vm, value)?
            } else {
                Value::Null
            };
            vm.write_byref(output, value)?;
            return Ok(Some(Value::I32(i32::from(success))));
        }
        if p == [VERSION, VERSION] && r == BOOL {
            let order = comparison(vm, &args[0], &args[1])?;
            let value = match e.name.as_str() {
                "op_Equality" => order == 0,
                "op_Inequality" => order != 0,
                "op_LessThan" => order < 0,
                "op_LessThanOrEqual" => order <= 0,
                "op_GreaterThan" => order > 0,
                "op_GreaterThanOrEqual" => order >= 0,
                _ => return Err(unsupported(e)),
            };
            return Ok(Some(Value::I32(i32::from(value))));
        }
    }
    Err(unsupported(e))
}
