use super::*;

pub(super) enum Formatted {
    Name(usize),
    Text(Vec<u16>),
}

fn flags(vm: &mut Runtime, info: &Info, mut bits: u64) -> VmResult<Option<Formatted>> {
    if bits == 0 {
        return Ok(Some(
            if info.entries.first().is_some_and(|entry| entry.bits == 0) {
                Formatted::Name(0)
            } else {
                Formatted::Text(vec![b'0' as u16])
            },
        ));
    }
    let Some(mut index) = info.entries.iter().rposition(|entry| entry.bits <= bits) else {
        return Ok(None);
    };
    if info.entries[index].bits == bits {
        return Ok(Some(Formatted::Name(index)));
    }
    let mut found = [0usize; 64];
    let mut count = 0;
    loop {
        let current = info.entries[index].bits;
        if index == 0 && current == 0 {
            break;
        }
        if bits & current == current {
            if count == found.len() {
                return Err(invalid("Enum flag metadata exceeded bit width").into());
            }
            found[count] = index;
            count += 1;
            bits &= !current;
            if bits == 0 {
                break;
            }
        }
        if index == 0 {
            break;
        }
        index -= 1;
    }
    if bits != 0 {
        return Ok(None);
    }
    let length = found[..count]
        .iter()
        .try_fold(count.saturating_sub(1) * 2, |sum, &index| {
            sum.checked_add(info.entries[index].name.encode_utf16().count())
        })
        .ok_or_else(|| Error::ResourceLimit("Enum flag name length overflow".into()))?;
    charge(vm, length)?;
    let mut text = Vec::new();
    text.try_reserve_exact(length)
        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
    for (position, &index) in found[..count].iter().rev().enumerate() {
        if position > 0 {
            text.extend([b',' as u16, b' ' as u16]);
        }
        text.extend(info.entries[index].name.encode_utf16());
    }
    Ok(Some(Formatted::Text(text)))
}

pub(super) fn format(
    vm: &mut Runtime,
    info: &Info,
    bits: u64,
    specifier: &[u16],
) -> VmResult<Formatted> {
    let specifier = match specifier {
        [] => b'G',
        [unit] if *unit <= 127 => (*unit as u8).to_ascii_uppercase(),
        _ => return Err(invalid_format()),
    };
    match specifier {
        b'G' | b'F' => {
            if specifier == b'F' || info.flags {
                if let Some(result) = flags(vm, info, bits)? {
                    return Ok(result);
                }
            } else if let Some(index) = named_index(info, bits) {
                return Ok(Formatted::Name(index));
            }
            Ok(Formatted::Text(
                decimal(&info.storage, bits).encode_utf16().collect(),
            ))
        }
        b'D' => Ok(Formatted::Text(
            decimal(&info.storage, bits).encode_utf16().collect(),
        )),
        b'X' => Ok(Formatted::Text(
            format!("{:0width$X}", bits, width = width(&info.storage) / 4)
                .encode_utf16()
                .collect(),
        )),
        _ => Err(invalid_format()),
    }
}

pub(super) fn units(info: &Info, formatted: &Formatted) -> Vec<u16> {
    match formatted {
        Formatted::Name(index) => info.entries[*index].name.encode_utf16().collect(),
        Formatted::Text(text) => text.clone(),
    }
}

pub(super) fn finish(vm: &mut Runtime, info: &Info, formatted: Formatted) -> VmResult<Value> {
    Ok(match formatted {
        Formatted::Name(index) => name_value(vm, info, index)?,
        Formatted::Text(text) => Value::Object(vm.string_utf16(text)?),
    })
}

pub(super) fn try_format(
    vm: &mut Runtime,
    info: &Info,
    raw: u64,
    destination: &Value,
    written: &Value,
    spec: &Value,
) -> VmResult<Option<Value>> {
    let written = out_ref(vm, written, &TypeHandle::builtin(8))?;
    let spec = vm.span_char_text(spec)?;
    let formatted = format(vm, info, raw, &spec)?;
    let text = units(info, &formatted);
    let (ty, _, _, count) = vm.span_parts(destination)?;
    if vm.base_type_name(&ty)? != "System.Span`1" || ty.generic_args != [TypeHandle::builtin(3)] {
        return Err(invalid("Enum.TryFormat requires Span<Char>").into());
    }
    if text.len() > count as usize {
        vm.write_byref(&written, Value::I32(0))?;
        return Ok(Some(Value::I32(0)));
    }
    charge(vm, text.len())?;
    let values = text
        .iter()
        .map(|unit| Value::I32(i32::from(*unit)))
        .collect::<Vec<_>>();
    vm.span_write_values(destination, 0, &values)?;
    vm.write_byref(&written, Value::I32(text.len() as i32))?;
    Ok(Some(Value::I32(1)))
}
