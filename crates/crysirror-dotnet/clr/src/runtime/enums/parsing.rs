use super::*;

fn whitespace(unit: u16) -> bool {
    matches!(unit, 9..=13 | 32 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

fn trim(mut units: &[u16]) -> &[u16] {
    while units.first().copied().is_some_and(whitespace) {
        units = &units[1..];
    }
    while units.last().copied().is_some_and(whitespace) {
        units = &units[..units.len() - 1];
    }
    units
}

enum Numeric {
    Value(u64),
    Overflow,
    NotNumeric,
}

fn numeric(units: &[u16], storage: &TypeHandle) -> Numeric {
    let mut position = 0;
    let negative = units.first() == Some(&(b'-' as u16));
    if matches!(units.first().copied(), Some(43 | 45)) {
        position += 1;
    }
    let first = position;
    let mut magnitude = Some(0u64);
    while let Some(&unit @ 48..=57) = units.get(position) {
        magnitude = magnitude.and_then(|m| m.checked_mul(10)?.checked_add((unit - 48) as u64));
        position += 1;
    }
    if position == first {
        return Numeric::NotNumeric;
    }
    while units
        .get(position)
        .is_some_and(|unit| matches!(unit, 9..=13 | 32))
    {
        position += 1;
    }
    // Number's trailing NUL acceptance is distinct from enum name trimming.
    if units[position..].iter().any(|&unit| unit != 0) {
        return Numeric::NotNumeric;
    }
    let Some(magnitude) = magnitude else {
        return Numeric::Overflow;
    };
    let signed = matches!(storage.token, 4 | 6 | 8 | 10);
    let limit = if signed {
        (1u64 << (width(storage) - 1)) - u64::from(!negative)
    } else {
        mask(storage)
    };
    if magnitude > limit || !signed && negative && magnitude != 0 {
        return Numeric::Overflow;
    }
    Numeric::Value(if negative {
        0u64.wrapping_sub(magnitude) & mask(storage)
    } else {
        magnitude
    })
}

pub(super) fn parse(
    vm: &mut Runtime,
    info: &Info,
    mut input: &[u16],
    ignore_case: bool,
    throwing: bool,
) -> VmResult<Option<u64>> {
    charge(vm, input.len())?;
    while input.first().copied().is_some_and(whitespace) {
        input = &input[1..];
    }
    if input.is_empty() {
        return if throwing {
            Err(parameter(vm, "System.ArgumentException", "value"))
        } else {
            Ok(None)
        };
    }
    if matches!(input[0], 43 | 45 | 48..=57) {
        match numeric(input, &info.storage) {
            Numeric::Value(value) => return Ok(Some(value)),
            Numeric::Overflow => {
                return if throwing {
                    Err(managed(
                        "System.OverflowException",
                        "Value was either too large or too small for the enum underlying type.",
                    )
                    .into())
                } else {
                    Ok(None)
                }
            }
            Numeric::NotNumeric => {}
        }
    }
    let mut result = 0;
    for part in input.split(|&unit| unit == b',' as u16) {
        let part = trim(part);
        let mut found = None;
        for entry in &info.entries {
            charge(vm, part.len().max(1))?;
            let name: Vec<_> = entry.name.encode_utf16().collect();
            let equal = if ignore_case {
                vm.globalization_ordinal_ignore_case_units(part, &name)?
            } else {
                part == name
            };
            if equal {
                found = Some(entry.bits);
                break;
            }
        }
        let Some(raw) = found else {
            return if throwing {
                Err(managed(
                    "System.ArgumentException",
                    &format!(
                        "Requested value '{}' was not found.",
                        String::from_utf16_lossy(input)
                    ),
                )
                .into())
            } else {
                Ok(None)
            };
        };
        result |= raw;
    }
    Ok(Some(result))
}
