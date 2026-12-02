//! Invariant text contracts for the fixed CoreCLR 8 BigInteger span surface.
//! Parsing and rounding operate on numerical limbs/digits, never host floats.
use super::*;

pub(super) fn format_error() -> Error {
    managed(
        "System.FormatException",
        "invalid BigInteger numeric text or format",
    )
}

fn reserve_string(length: usize, work: &mut Work) -> Result<String> {
    work.charge(length)?;
    let mut result = String::new();
    result.try_reserve_exact(length).map_err(|_| memory())?;
    Ok(result)
}

fn whitespace(unit: u16) -> bool {
    unit == 32 || (9..=13).contains(&unit)
}

fn hex(unit: u16) -> Option<u32> {
    match unit {
        48..=57 => Some(u32::from(unit - 48)),
        65..=70 => Some(u32::from(unit - 55)),
        97..=102 => Some(u32::from(unit - 87)),
        _ => None,
    }
}

/// The v8.0.22 BigNumber validator predates BinaryNumber, unlike Decimal's
/// separate byte-span validator. Provider lookup occurs before this validation.
pub(super) fn valid_style(style: i32) -> bool {
    style >= 0 && style & !0x3ff == 0 && (style & 0x200 == 0 || style & !0x203 == 0)
}

pub(super) fn parse(input: &[u16], style: i32, work: &mut Work) -> Result<Integer> {
    work.charge(input.len())?;
    let allowed = |flag| style & flag != 0;
    let hexadecimal = allowed(0x200);
    let mut at = 0;
    let mut sign_seen = false;
    let mut negative = false;
    let mut parenthesis = false;
    let mut currency_seen = false;
    let mut currency_available = allowed(0x100);
    // Match the invariant prefix state machine. In particular '- 1' is not
    // accepted, while '-¤ 1' may contain the configured leading whitespace.
    while let Some(&unit) = input.get(at) {
        if whitespace(unit) && allowed(1) && (!sign_seen || currency_seen) {
        } else if allowed(4) && !sign_seen && matches!(unit, 43 | 45) {
            sign_seen = true;
            negative = unit == 45;
        } else if allowed(16) && !sign_seen && unit == 40 {
            sign_seen = true;
            negative = true;
            parenthesis = true;
        } else if currency_available && unit == 0xa4 {
            currency_available = false;
            currency_seen = true;
        } else {
            break;
        }
        at += 1;
    }
    let mut digits = Vec::<u8>::new();
    digits
        .try_reserve_exact(input.len().saturating_sub(at))
        .map_err(|_| memory())?;
    let mut any_digit = false;
    let mut nonzero = false;
    let mut point = false;
    let mut scale = 0i64;
    while let Some(&unit) = input.get(at) {
        let digit = if hexadecimal {
            hex(unit)
        } else if (48..=57).contains(&unit) {
            Some(u32::from(unit - 48))
        } else {
            None
        };
        if let Some(digit) = digit {
            any_digit = true;
            if digit != 0 || nonzero || hexadecimal {
                digits.push(digit as u8);
                if !point {
                    scale += 1;
                }
                nonzero = true;
            } else if point {
                scale -= 1;
            }
        } else if unit == 46 && allowed(32) && !point {
            point = true;
        } else if unit == 44 && allowed(64) && any_digit && !point {
            // CLR does not require conventional three-digit group lengths.
        } else {
            break;
        }
        at += 1;
    }
    if !any_digit {
        return Err(format_error());
    }
    if allowed(128) && input.get(at).is_some_and(|unit| matches!(unit, 69 | 101)) {
        at += 1;
        let exponent_negative = input.get(at) == Some(&45);
        if input.get(at).is_some_and(|unit| matches!(unit, 43 | 45)) {
            at += 1;
        }
        let start = at;
        let mut exponent = 0i64;
        let mut too_large = false;
        while let Some(&unit) = input.get(at).filter(|&&unit| (48..=57).contains(&unit)) {
            if exponent >= 100_000_000 {
                too_large = true;
            } else if !too_large {
                exponent = exponent * 10 + i64::from(unit - 48);
            }
            at += 1;
        }
        if start == at {
            return Err(format_error());
        }
        if too_large {
            exponent = i64::from(i32::MAX);
            scale = 0;
        }
        scale += if exponent_negative {
            -exponent
        } else {
            exponent
        };
    }
    while let Some(&unit) = input.get(at) {
        if whitespace(unit) && allowed(2) {
        } else if allowed(8) && !sign_seen && matches!(unit, 43 | 45) {
            sign_seen = true;
            negative = unit == 45;
        } else if parenthesis && unit == 41 {
            parenthesis = false;
        } else if currency_available && unit == 0xa4 {
            currency_available = false;
        } else {
            break;
        }
        at += 1;
    }
    if parenthesis || input[at..].iter().any(|&unit| unit != 0) {
        return Err(format_error());
    }
    if hexadecimal {
        let length = digits.len().checked_add(7).ok_or_else(memory)? / 8;
        let mut words = work.words(length)?;
        let negative = digits[0] >= 8;
        for (index, &digit) in digits.iter().rev().enumerate() {
            words[index / 8] |= u32::from(digit) << ((index % 8) * 4);
        }
        if negative {
            let partial = digits.len() % 8;
            if partial != 0 {
                *words.last_mut().unwrap() |= u32::MAX << (partial * 4);
            }
            let mut carry = 1u64;
            for word in &mut words {
                let next = u64::from(!*word) + carry;
                *word = next as u32;
                carry = next >> 32;
            }
        }
        return Ok(Integer::normalized(if negative { -1 } else { 1 }, words));
    }
    // The original parser resets scale for a number with no nonzero digit.
    if !nonzero {
        return Ok(Integer::zero());
    }
    if scale >= i64::from(i32::MAX) {
        return Err(overflow());
    }
    if scale < 0 {
        return Err(format_error());
    }
    let count = usize::try_from(scale).map_err(|_| memory())?;
    if digits
        .get(count..)
        .is_some_and(|fraction| fraction.iter().any(|&digit| digit != 0))
    {
        return Err(format_error());
    }
    work.charge(count)?;
    let mut words = Vec::<u32>::new();
    for index in 0..count {
        work.charge(words.len().checked_add(1).ok_or_else(memory)?)?;
        let mut carry = u64::from(digits.get(index).copied().unwrap_or(0));
        for word in &mut words {
            let next = u64::from(*word) * 10 + carry;
            *word = next as u32;
            carry = next >> 32;
        }
        if carry != 0 {
            words.try_reserve(1).map_err(|_| memory())?;
            words.push(carry as u32);
        }
    }
    Ok(Integer::normalized(if negative { -1 } else { 1 }, words))
}

/// None precision distinguishes a single letter from "F\0" (explicit zero).
fn specifier(format: &[u16], work: &mut Work) -> Result<(u8, Option<usize>)> {
    work.charge(format.len())?;
    if format.is_empty() {
        return Ok((b'R', None));
    }
    if format[0] == 0 {
        return Ok((0, None));
    }
    let first = format[0];
    if first > 0x7f || !(first as u8).is_ascii_alphabetic() {
        return Err(Error::Unsupported(
            "custom BigInteger formatting is not implemented".into(),
        ));
    }
    let mut index = 1;
    let mut precision = 0usize;
    while let Some(&unit) = format.get(index).filter(|&&unit| (48..=57).contains(&unit)) {
        if precision >= 100_000_000 {
            return Err(format_error());
        }
        precision = precision * 10 + usize::from(unit - 48);
        index += 1;
    }
    if index < format.len() && format[index] != 0 {
        return Err(Error::Unsupported(
            "custom BigInteger formatting is not implemented".into(),
        ));
    }
    Ok((
        first as u8,
        if format.len() == 1 {
            None
        } else {
            Some(precision)
        },
    ))
}

fn hex_format(value: &Integer, upper: bool, precision: usize, work: &mut Work) -> Result<String> {
    let bytes = value.to_bytes(false, true, work)?;
    let length = bytes.len().checked_mul(2).ok_or_else(memory)?;
    let symbols = if upper {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    };
    let first = bytes[0];
    let omit_high = first < 8 || first > 0xf7;
    let minimum = length - usize::from(omit_high);
    let mut result = reserve_string(minimum.max(precision), work)?;
    for _ in minimum..precision {
        result.push(if value.sign < 0 {
            symbols[15] as char
        } else {
            '0'
        });
    }
    for (index, &byte) in bytes.iter().enumerate() {
        if index != 0 || !omit_high {
            result.push(symbols[(byte >> 4) as usize] as char);
        }
        result.push(symbols[(byte & 15) as usize] as char);
    }
    Ok(result)
}

fn decimal_padding(value: &Integer, precision: usize, work: &mut Work) -> Result<String> {
    let text = value.decimal(work)?;
    let sign = usize::from(value.sign < 0);
    let digits = text.len() - sign;
    if precision <= digits {
        return Ok(text);
    }
    let mut result = reserve_string(precision.checked_add(sign).ok_or_else(memory)?, work)?;
    if sign != 0 {
        result.push('-');
    }
    for _ in digits..precision {
        result.push('0');
    }
    result.push_str(&text[sign..]);
    Ok(result)
}

fn scientific(
    value: &Integer,
    precision: usize,
    upper: bool,
    general: bool,
    work: &mut Work,
) -> Result<String> {
    let original = value.decimal(work)?;
    let digits = original
        .as_bytes()
        .strip_prefix(b"-")
        .unwrap_or(original.as_bytes());
    let keep = precision.checked_add(1).ok_or_else(memory)?;
    work.charge(keep)?;
    let mut rounded = Vec::new();
    rounded.try_reserve_exact(keep).map_err(|_| memory())?;
    rounded.extend_from_slice(&digits[..digits.len().min(keep)]);
    let mut exponent = if value.sign == 0 { 0 } else { digits.len() - 1 };
    if digits.get(keep).is_some_and(|&next| next >= b'5') {
        let mut index = rounded.len();
        while index > 0 && rounded[index - 1] == b'9' {
            rounded[index - 1] = b'0';
            index -= 1;
        }
        if index == 0 {
            rounded[0] = b'1';
            exponent += 1;
        } else {
            rounded[index - 1] += 1;
        }
    }
    if general {
        while rounded.len() > 1 && rounded.last() == Some(&b'0') {
            rounded.pop();
        }
    } else {
        rounded.resize(keep, b'0');
    }
    let mut result = reserve_string(rounded.len().checked_add(32).ok_or_else(memory)?, work)?;
    if value.sign < 0 {
        result.push('-');
    }
    result.push(rounded[0] as char);
    if rounded.len() > 1 {
        result.push('.');
        for &digit in &rounded[1..] {
            result.push(digit as char);
        }
    }
    result.push(if upper { 'E' } else { 'e' });
    result.push('+');
    let exponent = exponent.to_string();
    for _ in exponent.len()..if general { 2 } else { 3 } {
        result.push('0');
    }
    result.push_str(&exponent);
    Ok(result)
}

pub(super) fn format(value: &Integer, format: &[u16], work: &mut Work) -> Result<String> {
    let (kind, precision) = specifier(format, work)?;
    let upper = kind.to_ascii_uppercase();
    if matches!(upper, b'D' | b'G' | b'R') {
        return decimal_padding(value, precision.unwrap_or(0), work);
    }
    if upper == b'X' {
        return hex_format(value, kind == b'X', precision.unwrap_or(0), work);
    }
    if upper == b'B' {
        // CoreCLR 8 delegates the small representation to Int32 formatting.
        // Its older arbitrary-precision formatter does not implement B.
        if value.words.len() > 1
            || value
                .words
                .first()
                .is_some_and(|&word| word > i32::MAX as u32)
        {
            return Err(format_error());
        }
        let word = value.words.first().copied().unwrap_or(0);
        let bits = if value.sign < 0 {
            word.wrapping_neg()
        } else {
            word
        };
        let width = ((32 - bits.leading_zeros()) as usize).max(1);
        let mut result = reserve_string(width.max(precision.unwrap_or(0)), work)?;
        for _ in width..precision.unwrap_or(0) {
            result.push('0');
        }
        for index in (0..width).rev() {
            result.push(if bits & (1u32 << index) == 0 {
                '0'
            } else {
                '1'
            });
        }
        return Ok(result);
    }
    if upper == b'E' {
        return scientific(value, precision.unwrap_or(6), kind == b'E', false, work);
    }
    if kind == 0 {
        // A leading NUL reaches the old general formatter, while an empty
        // format selects BigInteger's exact R path. Keep that CoreCLR quirk.
        let result = value.decimal(work)?;
        if result.len() - usize::from(value.sign < 0) <= 29 {
            return Ok(result);
        }
        return scientific(value, 28, true, true, work);
    }
    if !matches!(upper, b'F' | b'N' | b'C' | b'P') {
        return Err(format_error());
    }
    let decimals = precision.unwrap_or(2);
    let original = value.decimal(work)?;
    let source = original.strip_prefix('-').unwrap_or(&original);
    let extra = if upper == b'P' && value.sign != 0 {
        2
    } else {
        0
    };
    let digits = source.len().checked_add(extra).ok_or_else(memory)?;
    let grouped = upper != b'F';
    let capacity = digits
        .checked_add(digits / 3)
        .and_then(|n| n.checked_add(decimals))
        .and_then(|n| n.checked_add(12))
        .ok_or_else(memory)?;
    let mut result = reserve_string(capacity, work)?;
    if value.sign < 0 {
        result.push(if upper == b'C' { '(' } else { '-' });
    }
    if upper == b'C' {
        result.push('\u{a4}');
    }
    for index in 0..digits {
        if grouped && index != 0 && (digits - index).is_multiple_of(3) {
            result.push(',');
        }
        result.push(source.as_bytes().get(index).copied().unwrap_or(b'0') as char);
    }
    if decimals != 0 {
        result.push('.');
        for _ in 0..decimals {
            result.push('0');
        }
    }
    if upper == b'P' {
        result.push_str(" %");
    }
    if upper == b'C' && value.sign < 0 {
        result.push(')');
    }
    Ok(result)
}
