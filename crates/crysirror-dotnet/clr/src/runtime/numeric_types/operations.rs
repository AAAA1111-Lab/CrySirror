use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Source {
    Signed(i128),
    Unsigned(u128),
    Float(f64),
}
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Mode {
    Checked,
    Truncating,
    Saturating,
}

pub(super) fn source(vm: &Runtime, input: &Value, name: &str) -> Result<Source> {
    if let Some(kind) = Kind::from_name(name) {
        let number = operand(vm, input, kind)?;
        return Ok(match kind {
            Kind::Signed => Source::Signed(number.signed()),
            Kind::Unsigned => Source::Unsigned(number.bits),
            Kind::Half => Source::Float(half::to_double(number.bits as u16)),
        });
    }
    Ok(match name {
        "System.SByte" => Source::Signed(input.as_i32()? as i8 as i128),
        "System.Byte" => Source::Unsigned(input.as_i32()? as u8 as u128),
        "System.Int16" => Source::Signed(input.as_i32()? as i16 as i128),
        "System.UInt16" | "System.Char" => Source::Unsigned(input.as_i32()? as u16 as u128),
        "System.Int32" => Source::Signed(i128::from(input.as_i32()?)),
        "System.UInt32" => Source::Unsigned(u128::from(input.as_i32()? as u32)),
        "System.Int64" => Source::Signed(i128::from(input.as_i64()?)),
        "System.UInt64" => Source::Unsigned(u128::from(input.as_i64()? as u64)),
        "System.IntPtr" => {
            let Value::NativeInt(n) = input else {
                return Err(invalid("native integer conversion payload"));
            };
            Source::Signed(*n as i128)
        }
        "System.UIntPtr" => {
            let Value::NativeInt(n) = input else {
                return Err(invalid("native integer conversion payload"));
            };
            Source::Unsigned(*n as usize as u128)
        }
        // The evaluation stack can retain a widened F even for an R4
        // local. Apply the declared width before formatting or converting.
        // Boxed receiver identity is checked by the calling intrinsic.
        "System.Single" => Source::Float(match input {
            Value::F32(n) => f64::from(*n),
            Value::F64(n) => f64::from(*n as f32),
            _ => return Err(invalid("Single conversion payload")),
        }),
        "System.Double" => Source::Float(match input {
            Value::F64(n) => *n,
            Value::F32(n) => f64::from(*n),
            _ => return Err(invalid("Double conversion payload")),
        }),
        "System.Decimal" => {
            let (w, negative) = decimal::integer_words(vm, input)?;
            let magnitude = u128::from(w[0]) | (u128::from(w[1]) << 32) | (u128::from(w[2]) << 64);
            Source::Signed(if negative {
                -(magnitude as i128)
            } else {
                magnitude as i128
            })
        }
        _ => {
            return Err(Error::Unsupported(format!(
                "numeric conversion from {name}"
            )))
        }
    })
}
pub(super) fn to_fixed(kind: Kind, source: Source, mode: Mode) -> Result<Number> {
    let bits = match (kind, source) {
        (Kind::Signed, Source::Signed(n)) => n as u128,
        (Kind::Signed, Source::Unsigned(n)) => {
            if mode == Mode::Checked && n > i128::MAX as u128 {
                return Err(overflow());
            }
            if mode == Mode::Saturating {
                n.min(i128::MAX as u128)
            } else {
                n
            }
        }
        (Kind::Unsigned, Source::Unsigned(n)) => n,
        (Kind::Unsigned, Source::Signed(n)) => {
            if mode == Mode::Checked && n < 0 {
                return Err(overflow());
            }
            if mode == Mode::Saturating {
                n.max(0) as u128
            } else {
                n as u128
            }
        }
        (Kind::Signed, Source::Float(n)) => {
            if mode == Mode::Checked
                && (!n.is_finite() || n < -(2f64.powi(127)) || n >= 2f64.powi(127))
            {
                return Err(overflow());
            }
            (n as i128) as u128
        }
        (Kind::Unsigned, Source::Float(n)) => {
            // Int128/UInt128's library casts validate the source before
            // truncation. In particular, even a negative fraction overflows.
            if mode == Mode::Checked && (!n.is_finite() || n < 0.0 || n >= 2f64.powi(128)) {
                return Err(overflow());
            }
            n as u128
        }
        (Kind::Half, Source::Float(n)) => u128::from(half::from_double(n)),
        (Kind::Half, Source::Signed(n)) => u128::from(half::from_single(n as f32)),
        (Kind::Half, Source::Unsigned(n)) => u128::from(half::from_single(n as f32)),
    };
    Ok(Number { kind, bits })
}
pub(super) fn primitive_shape(name: &str) -> Option<(bool, u32)> {
    Some(match name {
        "System.SByte" => (true, 8),
        "System.Byte" => (false, 8),
        "System.Int16" => (true, 16),
        "System.UInt16" | "System.Char" => (false, 16),
        "System.Int32" => (true, 32),
        "System.UInt32" => (false, 32),
        "System.Int64" => (true, 64),
        "System.UInt64" => (false, 64),
        "System.IntPtr" => (true, isize::BITS),
        "System.UIntPtr" => (false, usize::BITS),
        _ => return None,
    })
}
pub(super) fn primitive_value(name: &str, bits: u128) -> Result<Value> {
    Ok(match name {
        "System.SByte" => Value::I32(bits as i8 as i32),
        "System.Byte" => Value::I32(bits as u8 as i32),
        "System.Int16" => Value::I32(bits as i16 as i32),
        "System.UInt16" | "System.Char" => Value::I32(bits as u16 as i32),
        "System.Int32" | "System.UInt32" => Value::I32(bits as i32),
        "System.Int64" | "System.UInt64" => Value::I64(bits as i64),
        "System.IntPtr" | "System.UIntPtr" => Value::NativeInt(bits as isize),
        _ => return Err(invalid("unknown primitive numeric output")),
    })
}
pub(super) fn to_primitive(name: &str, source: Source, mode: Mode) -> Result<Value> {
    if matches!(name, "System.Single" | "System.Double") {
        return Ok(match (name, source) {
            ("System.Single", Source::Signed(n)) => Value::F32(n as f32),
            ("System.Single", Source::Unsigned(n)) => Value::F32(n as f32),
            ("System.Single", Source::Float(n)) => Value::F32(n as f32),
            (_, Source::Signed(n)) => Value::F64(n as f64),
            (_, Source::Unsigned(n)) => Value::F64(n as f64),
            (_, Source::Float(n)) => Value::F64(n),
        });
    }
    let (signed, width) = primitive_shape(name)
        .ok_or_else(|| Error::Unsupported(format!("numeric conversion to {name}")))?;
    let maximum = if signed {
        (1u128 << (width - 1)) - 1
    } else {
        (1u128 << width) - 1
    };
    let minimum = if signed { -(1i128 << (width - 1)) } else { 0 };
    let bits = match source {
        Source::Signed(n) => {
            if mode == Mode::Checked && (n < minimum || n > maximum as i128) {
                return Err(overflow());
            }
            if mode == Mode::Saturating {
                n.clamp(minimum, maximum as i128) as u128
            } else {
                n as u128
            }
        }
        Source::Unsigned(n) => {
            if mode == Mode::Checked && n > maximum {
                return Err(overflow());
            }
            if mode == Mode::Saturating {
                n.min(maximum)
            } else {
                n
            }
        }
        Source::Float(n) => {
            let truncated = n.trunc();
            if mode == Mode::Checked {
                if !truncated.is_finite()
                    || truncated < minimum as f64
                    || truncated >= (maximum + 1) as f64
                {
                    return Err(overflow());
                }
                (truncated as i128) as u128
            } else if mode == Mode::Saturating {
                if n.is_nan() {
                    0
                } else if n < minimum as f64 {
                    minimum as u128
                } else if n >= (maximum + 1) as f64 {
                    maximum
                } else {
                    (truncated as i128) as u128
                }
            } else if truncated.is_finite() {
                // Every finite Half fits in Int32; smaller targets preserve
                // the actual CLR unchecked truncation of the intermediate.
                (truncated as i128) as u128
            } else if width < 32 {
                0
            } else if signed {
                minimum as u128
            } else if width == 64 && n == f64::NEG_INFINITY {
                1u128 << 63
            } else {
                0
            }
        }
    };
    primitive_value(name, bits)
}
fn conversion(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    result: &str,
) -> VmResult<Option<Value>> {
    if p.len() != 1 || args.len() != 1 || e.signature.has_this {
        return Err(unsupported(e));
    }
    let mode = match e.name.as_str() {
        "op_CheckedExplicit" | "CreateChecked" => Mode::Checked,
        "CreateSaturating" => Mode::Saturating,
        _ => Mode::Truncating,
    };
    let name = p[0].as_str();
    if result == "System.Half" && name == "System.Decimal" {
        let float = decimal::numeric_single(vm, &args[0])?;
        return Ok(Some(value(
            vm,
            Number {
                kind: Kind::Half,
                bits: u128::from(half::from_single(float)),
            },
        )));
    }
    if result == "System.Decimal" && name == "System.Half" {
        let number = operand(vm, &args[0], Kind::Half)?;
        return Ok(Some(decimal::from_numeric_single(vm, number.float())?));
    }
    if name == "System.Half" && matches!(result, "System.Single" | "System.Double") {
        let bits = operand(vm, &args[0], Kind::Half)?.bits as u16;
        return Ok(Some(if result == "System.Single" {
            Value::F32(half::to_single(bits))
        } else {
            Value::F64(half::to_double(bits))
        }));
    }
    let source = source(vm, &args[0], name)?;
    if let Some(target) = Kind::from_name(result) {
        let mode = if name == "System.Decimal" {
            if !e.name.starts_with("Create") {
                Mode::Checked
            } else if mode == Mode::Truncating {
                Mode::Saturating
            } else {
                mode
            }
        } else {
            mode
        };
        return Ok(Some(value(vm, to_fixed(target, source, mode)?)));
    }
    if result == "System.Decimal" {
        let (magnitude, negative) = match source {
            Source::Signed(n) => (n.unsigned_abs(), n < 0),
            Source::Unsigned(n) => (n, false),
            _ => return Err(unsupported(e)),
        };
        if magnitude >> 96 != 0 {
            return Err(overflow().into());
        }
        return Ok(Some(decimal::from_integer_words(
            vm,
            [
                magnitude as u32,
                (magnitude >> 32) as u32,
                (magnitude >> 64) as u32,
            ],
            negative,
        )));
    }
    Ok(Some(to_primitive(result, source, mode)?))
}
fn zero_divisor(number: Number) -> Error {
    // The selected CoreCLR 8 UInt128 long-division helper reports a range
    // failure for a zero divisor when the dividend needs its high word.
    // The one-word fast path reports DivideByZeroException. This applies to
    // division, remainder and DivRem; keep the independently observed profile.
    let magnitude = if number.kind == Kind::Signed {
        number.signed().unsigned_abs()
    } else {
        number.bits
    };
    if magnitude >> 64 != 0 {
        managed(
            "System.ArgumentOutOfRangeException",
            "128-bit division helper range",
        )
    } else {
        managed("System.DivideByZeroException", "numeric division by zero")
    }
}
fn binary(kind: Kind, name: &str, a: Number, b: Number) -> Result<Number> {
    let checked = name.starts_with("op_Checked");
    let op = name
        .trim_start_matches("op_Checked")
        .trim_start_matches("op_");
    if kind == Kind::Half {
        if matches!(op, "BitwiseAnd" | "BitwiseOr" | "ExclusiveOr") {
            return Ok(Number {
                kind,
                bits: match op {
                    "BitwiseAnd" => a.bits & b.bits,
                    "BitwiseOr" => a.bits | b.bits,
                    _ => a.bits ^ b.bits,
                },
            });
        }
        if !matches!(
            op,
            "Addition" | "Subtraction" | "Multiply" | "Division" | "Modulus"
        ) {
            return Err(Error::Unsupported(format!("Half arithmetic {name}")));
        }
        let (x, y) = (a.float(), b.float());
        let bits = if op == "Modulus" && (x.is_nan() || x.is_infinite() || y == 0.0) {
            0xfe00
        } else if matches!(op, "Addition" | "Multiply") && y.is_nan() {
            // The selected CoreCLR8 scalar profile gives the right operand
            // priority for commutative operations, including its NaN payload.
            b.bits as u16 | 0x0200
        } else if x.is_nan() {
            a.bits as u16 | 0x0200
        } else if y.is_nan() {
            b.bits as u16 | 0x0200
        } else {
            let result = match op {
                "Addition" => x + y,
                "Subtraction" => x - y,
                "Multiply" => x * y,
                "Division" => x / y,
                "Modulus" => x % y,
                _ => unreachable!(),
            };
            if result.is_nan() {
                0xfe00
            } else {
                half::from_single(result)
            }
        };
        return Ok(Number {
            kind,
            bits: u128::from(bits),
        });
    }
    let bits = if kind == Kind::Signed {
        let (x, y) = (a.signed(), b.signed());
        match op {
            "Addition" => {
                (if checked {
                    x.checked_add(y).ok_or_else(overflow)?
                } else {
                    x.wrapping_add(y)
                }) as u128
            }
            "Subtraction" => {
                (if checked {
                    x.checked_sub(y).ok_or_else(overflow)?
                } else {
                    x.wrapping_sub(y)
                }) as u128
            }
            "Multiply" => {
                (if checked {
                    x.checked_mul(y).ok_or_else(overflow)?
                } else {
                    x.wrapping_mul(y)
                }) as u128
            }
            "Division" => {
                if y == 0 {
                    return Err(zero_divisor(a));
                }
                x.checked_div(y).ok_or_else(overflow)? as u128
            }
            "Modulus" => {
                if y == 0 {
                    return Err(zero_divisor(a));
                }
                x.checked_rem(y).ok_or_else(overflow)? as u128
            }
            "BitwiseAnd" => a.bits & b.bits,
            "BitwiseOr" => a.bits | b.bits,
            "ExclusiveOr" => a.bits ^ b.bits,
            _ => return Err(Error::Unsupported(format!("Int128 arithmetic {name}"))),
        }
    } else {
        let (x, y) = (a.bits, b.bits);
        match op {
            "Addition" => {
                if checked {
                    x.checked_add(y).ok_or_else(overflow)?
                } else {
                    x.wrapping_add(y)
                }
            }
            "Subtraction" => {
                if checked {
                    x.checked_sub(y).ok_or_else(overflow)?
                } else {
                    x.wrapping_sub(y)
                }
            }
            "Multiply" => {
                if checked {
                    x.checked_mul(y).ok_or_else(overflow)?
                } else {
                    x.wrapping_mul(y)
                }
            }
            "Division" => {
                if y == 0 {
                    return Err(zero_divisor(a));
                }
                x / y
            }
            "Modulus" => {
                if y == 0 {
                    return Err(zero_divisor(a));
                }
                x % y
            }
            "BitwiseAnd" => x & y,
            "BitwiseOr" => x | y,
            "ExclusiveOr" => x ^ y,
            _ => return Err(Error::Unsupported(format!("UInt128 arithmetic {name}"))),
        }
    };
    Ok(Number { kind, bits })
}
fn half_pick(a: Number, b: Number, max: bool, number: bool, magnitude: bool) -> Number {
    let (x, y) = (a.float(), b.float());
    if x.is_nan() {
        return if number {
            if y.is_nan() {
                a
            } else {
                b
            }
        } else {
            Number {
                bits: a.bits | 0x0200,
                ..a
            }
        };
    }
    if y.is_nan() {
        return if number {
            a
        } else {
            Number {
                bits: b.bits | 0x0200,
                ..b
            }
        };
    }
    let ordering = if magnitude {
        x.abs().partial_cmp(&y.abs()).unwrap()
    } else {
        x.partial_cmp(&y).unwrap()
    };
    if ordering == Ordering::Equal {
        if x == y {
            return if max {
                if a.bits & 0x8000 == 0 {
                    a
                } else {
                    b
                }
            } else if a.bits & 0x8000 != 0 {
                a
            } else {
                b
            };
        }
        return if (x > y) == max { a } else { b };
    }
    if (ordering == Ordering::Greater) == max {
        a
    } else {
        b
    }
}
fn scalar_property(kind: Kind, name: &str) -> Option<Number> {
    let bits = match (kind, name) {
        (_, "get_Zero" | "get_AdditiveIdentity") => 0,
        (Kind::Signed | Kind::Unsigned, "get_One" | "get_MultiplicativeIdentity") => 1,
        (Kind::Signed, "get_NegativeOne") => u128::MAX,
        (Kind::Signed | Kind::Unsigned, "get_AllBitsSet") => u128::MAX,
        (Kind::Signed, "get_MinValue") => i128::MIN as u128,
        (Kind::Signed, "get_MaxValue") => i128::MAX as u128,
        (Kind::Unsigned, "get_MinValue") => 0,
        (Kind::Unsigned, "get_MaxValue") => u128::MAX,
        (Kind::Half, "get_One" | "get_MultiplicativeIdentity") => 0x3c00,
        (Kind::Half, "get_AllBitsSet") => 0xffff,
        (Kind::Half, "get_NegativeOne") => 0xbc00,
        (Kind::Half, "get_Epsilon") => 1,
        (Kind::Half, "get_MaxValue") => 0x7bff,
        (Kind::Half, "get_MinValue") => 0xfbff,
        (Kind::Half, "get_NaN") => 0xfe00,
        (Kind::Half, "get_NegativeInfinity") => 0xfc00,
        (Kind::Half, "get_PositiveInfinity") => 0x7c00,
        (Kind::Half, "get_NegativeZero") => 0x8000,
        (Kind::Half, "get_E") => 0x4170,
        (Kind::Half, "get_Pi") => 0x4248,
        (Kind::Half, "get_Tau") => 0x4648,
        _ => return None,
    };
    Some(Number { kind, bits })
}
fn classify(number: Number, name: &str) -> Option<bool> {
    let float = number.float();
    let zero = if number.kind == Kind::Half {
        float == 0.0
    } else {
        number.bits == 0
    };
    Some(match name {
        "IsCanonical" => true,
        "IsComplexNumber" | "IsImaginaryNumber" => false,
        "IsFinite" => number.kind != Kind::Half || float.is_finite(),
        "IsInfinity" => number.kind == Kind::Half && float.is_infinite(),
        "IsNaN" => number.kind == Kind::Half && float.is_nan(),
        "IsInteger" => number.kind != Kind::Half || float.is_finite() && float.trunc() == float,
        "IsEvenInteger" => {
            if number.kind == Kind::Half {
                float.is_finite() && float.trunc() == float && float % 2.0 == 0.0
            } else {
                number.bits & 1 == 0
            }
        }
        "IsOddInteger" => {
            if number.kind == Kind::Half {
                float.is_finite() && float.trunc() == float && float % 2.0 != 0.0
            } else {
                number.bits & 1 != 0
            }
        }
        "IsNegative" => {
            if number.kind == Kind::Half {
                number.bits & 0x8000 != 0
            } else {
                number.kind == Kind::Signed && number.signed() < 0
            }
        }
        "IsPositive" => {
            if number.kind == Kind::Half {
                number.bits & 0x8000 == 0
            } else {
                number.kind == Kind::Unsigned || number.signed() >= 0
            }
        }
        "IsNegativeInfinity" => number.kind == Kind::Half && number.bits == 0xfc00,
        "IsPositiveInfinity" => number.kind == Kind::Half && number.bits == 0x7c00,
        "IsNormal" => {
            if number.kind == Kind::Half {
                number.bits & 0x7c00 != 0 && number.bits & 0x7c00 != 0x7c00
            } else {
                !zero
            }
        }
        "IsSubnormal" => number.kind == Kind::Half && number.bits & 0x7c00 == 0 && !zero,
        "IsRealNumber" => number.kind != Kind::Half || !float.is_nan(),
        "IsZero" => zero,
        "IsPow2" => {
            if number.kind == Kind::Half {
                float > 0.0
                    && float.is_finite()
                    && if number.bits & 0x7c00 == 0 {
                        (number.bits & 1023).is_power_of_two()
                    } else {
                        number.bits & 1023 == 0
                    }
            } else {
                number.bits.is_power_of_two()
                    && (number.kind == Kind::Unsigned || number.signed() > 0)
            }
        }
        _ => return None,
    })
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    kind: Kind,
    p: &[String],
    result: &str,
) -> VmResult<Option<Value>> {
    let name = e.name.as_str();
    let own = kind.name();
    if matches!(
        name,
        "op_Explicit"
            | "op_CheckedExplicit"
            | "op_Implicit"
            | "CreateChecked"
            | "CreateSaturating"
            | "CreateTruncating"
    ) {
        return conversion(vm, e, args, p, result);
    }
    if e.method_args.len() != 0 {
        return Err(unsupported(e));
    }
    if e.signature.has_this {
        if name == ".ctor"
            && kind != Kind::Half
            && p == ["System.UInt64", "System.UInt64"]
            && result == "System.Void"
        {
            let address = output_ref(vm, &args[0], Some(kind))?;
            let bits =
                (u128::from(args[1].as_i64()? as u64) << 64) | u128::from(args[2].as_i64()? as u64);
            let number = value(vm, Number { kind, bits });
            vm.write_byref(&address, number)?;
            return Ok(None);
        }
        let a = operand(vm, &args[0], kind)?;
        if name == "GetHashCode" && p.is_empty() && result == "System.Int32" {
            return Ok(Some(Value::I32(a.hash())));
        }
        if matches!(name, "Equals" | "CompareTo")
            && p.len() == 1
            && matches!(p[0].as_str(), "System.Object")
            || matches!(name, "Equals" | "CompareTo") && p == [own]
        {
            let b = read(vm, &args[1])?;
            if name == "Equals" && result == "System.Boolean" {
                return Ok(Some(Value::I32(i32::from(b.is_some_and(|b| a.equal(b))))));
            }
            if name == "CompareTo" && result == "System.Int32" {
                if matches!(args[1], Value::Null) {
                    return Ok(Some(Value::I32(1)));
                }
                let b = b.filter(|n| n.kind == kind).ok_or_else(|| {
                    managed(
                        "System.ArgumentException",
                        "numeric comparison type mismatch",
                    )
                })?;
                return Ok(Some(Value::I32(match a.compare(b) {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                })));
            }
        }
        return Err(unsupported(e));
    }
    if p.is_empty() && result == own {
        if let Some(number) = scalar_property(kind, name) {
            return Ok(Some(value(vm, number)));
        }
    }
    if name == "get_Radix" && p.is_empty() && result == "System.Int32" {
        return Ok(Some(Value::I32(2)));
    }
    if p == [own] {
        let a = operand(vm, &args[0], kind)?;
        if result == "System.Boolean" {
            if let Some(answer) = classify(a, name) {
                return Ok(Some(Value::I32(i32::from(answer))));
            }
        }
        if name == "Sign" && result == "System.Int32" {
            let sign = match kind {
                Kind::Signed => a.signed().signum() as i32,
                Kind::Unsigned => i32::from(a.bits != 0),
                Kind::Half => {
                    let n = a.float();
                    if n.is_nan() {
                        return Err(managed("System.ArithmeticException", "NaN has no sign").into());
                    }
                    if n == 0.0 {
                        0
                    } else if n < 0.0 {
                        -1
                    } else {
                        1
                    }
                }
            };
            return Ok(Some(Value::I32(sign)));
        }
        if result == own {
            let number = if kind != Kind::Half {
                let bits = match name {
                    "op_UnaryPlus" => a.bits,
                    "op_OnesComplement" => !a.bits,
                    "op_UnaryNegation" => a.bits.wrapping_neg(),
                    "op_CheckedUnaryNegation" => {
                        if kind == Kind::Signed {
                            a.signed().checked_neg().ok_or_else(overflow)? as u128
                        } else {
                            0u128.checked_sub(a.bits).ok_or_else(overflow)?
                        }
                    }
                    "op_Increment" | "op_CheckedIncrement" => {
                        binary(
                            kind,
                            if name.contains("Checked") {
                                "op_CheckedAddition"
                            } else {
                                "op_Addition"
                            },
                            a,
                            Number { kind, bits: 1 },
                        )?
                        .bits
                    }
                    "op_Decrement" | "op_CheckedDecrement" => {
                        binary(
                            kind,
                            if name.contains("Checked") {
                                "op_CheckedSubtraction"
                            } else {
                                "op_Subtraction"
                            },
                            a,
                            Number { kind, bits: 1 },
                        )?
                        .bits
                    }
                    "Abs" => {
                        if kind == Kind::Signed {
                            a.signed().checked_abs().ok_or_else(overflow)? as u128
                        } else {
                            a.bits
                        }
                    }
                    "LeadingZeroCount" => u128::from(a.bits.leading_zeros()),
                    "TrailingZeroCount" => u128::from(a.bits.trailing_zeros()),
                    "PopCount" => u128::from(a.bits.count_ones()),
                    "Log2" => {
                        if kind == Kind::Signed && a.signed() < 0 {
                            return Err(
                                managed("System.ArgumentOutOfRangeException", "value").into()
                            );
                        }
                        u128::from(if a.bits == 0 {
                            0
                        } else {
                            127 - a.bits.leading_zeros()
                        })
                    }
                    _ => return Err(unsupported(e)),
                };
                Number { kind, bits }
            } else {
                let bits = match name {
                    "op_UnaryPlus" => a.bits as u16,
                    "op_OnesComplement" => !(a.bits as u16),
                    "op_UnaryNegation" | "op_CheckedUnaryNegation" => half::quiet(a.bits as u16) ^ 0x8000,
                    "Abs" => half::quiet(a.bits as u16) & 0x7fff,
                    "op_Increment" | "op_CheckedIncrement" => {
                        binary(kind, "op_Addition", a, Number { kind, bits: 0x3c00 })?.bits as u16
                    }
                    "op_Decrement" | "op_CheckedDecrement" => {
                        binary(kind, "op_Subtraction", a, Number { kind, bits: 0x3c00 })?.bits
                            as u16
                    }
                    "BitIncrement" => {
                        let bits = a.bits as u16;
                        if a.float().is_nan() || bits == 0x7c00 {
                            bits
                        } else if bits == 0x8000 {
                            1
                        } else if bits & 0x8000 != 0 {
                            bits - 1
                        } else {
                            bits + 1
                        }
                    }
                    "BitDecrement" => {
                        let bits = a.bits as u16;
                        if a.float().is_nan() || bits == 0xfc00 {
                            bits
                        } else if bits == 0 {
                            0x8001
                        } else if bits & 0x8000 != 0 {
                            bits + 1
                        } else {
                            bits - 1
                        }
                    }
                    "Ceiling" | "Floor" | "Truncate" | "Round" | "Sqrt" => {
                        let f = a.float();
                        if f.is_nan() {
                            a.bits as u16 | 0x0200
                        } else if name == "Sqrt" && f < 0.0 {
                            0xfe00
                        } else {
                            half::from_single(match name {
                                "Ceiling" => f.ceil(),
                                "Floor" => f.floor(),
                                "Truncate" => f.trunc(),
                                "Round" => f.round_ties_even(),
                                _ => f.sqrt(),
                            })
                        }
                    }
                    _ => return Err(unsupported(e)),
                };
                Number {
                    kind,
                    bits: u128::from(bits),
                }
            };
            return Ok(Some(value(vm, number)));
        }
        if kind == Kind::Half && name == "ILogB" && result == "System.Int32" {
            let bits = a.bits as u16 & 0x7fff;
            let exponent = if bits == 0 {
                i32::MIN
            } else if bits >= 0x7c00 {
                i32::MAX
            } else if bits < 1024 {
                (15 - bits.leading_zeros()) as i32 - 24
            } else {
                (bits >> 10) as i32 - 15
            };
            return Ok(Some(Value::I32(exponent)));
        }
    }
    if p == [own, own] {
        let (a, b) = (operand(vm, &args[0], kind)?, operand(vm, &args[1], kind)?);
        if result == "System.Boolean" {
            let is_nan = kind == Kind::Half && (a.float().is_nan() || b.float().is_nan());
            let cmp = a.compare(b);
            let answer = match name {
                "op_Equality" => !is_nan && a.equal(b),
                "op_Inequality" => is_nan || !a.equal(b),
                "op_LessThan" => !is_nan && cmp == Ordering::Less,
                "op_GreaterThan" => !is_nan && cmp == Ordering::Greater,
                "op_LessThanOrEqual" => !is_nan && cmp != Ordering::Greater,
                "op_GreaterThanOrEqual" => !is_nan && cmp != Ordering::Less,
                _ => return Err(unsupported(e)),
            };
            return Ok(Some(Value::I32(i32::from(answer))));
        }
        if result == own {
            let number = if name.starts_with("op_") {
                binary(kind, name, a, b)?
            } else if name == "CopySign" {
                match kind {
                    Kind::Signed => {
                        let magnitude = a.signed().unsigned_abs();
                        if b.signed() >= 0 && magnitude > i128::MAX as u128 {
                            return Err(overflow().into());
                        }
                        Number {
                            kind,
                            bits: if b.signed() < 0 {
                                magnitude.wrapping_neg()
                            } else {
                                magnitude
                            },
                        }
                    }
                    Kind::Unsigned => a,
                    Kind::Half => Number {
                        kind,
                        bits: u128::from(half::quiet(
                            ((a.bits & 0x7fff) | (b.bits & 0x8000)) as u16,
                        )),
                    },
                }
            } else if matches!(
                name,
                "Max"
                    | "Min"
                    | "MaxMagnitude"
                    | "MinMagnitude"
                    | "MaxNumber"
                    | "MinNumber"
                    | "MaxMagnitudeNumber"
                    | "MinMagnitudeNumber"
            ) {
                let max = name.starts_with("Max");
                let magnitude = name.contains("Magnitude");
                if kind == Kind::Half {
                    half_pick(a, b, max, name.ends_with("Number"), magnitude)
                } else {
                    let cmp = if magnitude && kind == Kind::Signed {
                        a.signed()
                            .unsigned_abs()
                            .cmp(&b.signed().unsigned_abs())
                            .then_with(|| a.compare(b))
                    } else {
                        a.compare(b)
                    };
                    if (cmp == Ordering::Greater) == max {
                        a
                    } else {
                        b
                    }
                }
            } else {
                return Err(unsupported(e));
            };
            return Ok(Some(value(vm, number)));
        }
        if name == "DivRem" && kind != Kind::Half {
            let ty = vm.resolve_sig(
                e.assembly,
                &e.signature.return_type,
                &e.owner.generic_args,
                &e.method_args,
            )?;
            let q = binary(kind, "op_Division", a, b)?;
            let r = binary(kind, "op_Modulus", a, b)?;
            let values = [value(vm, q), value(vm, r)];
            return Ok(Some(vm.tuple_value(&ty, &values)?));
        }
    }
    if p == [own, "System.Int32"] && result == own && kind != Kind::Half {
        let a = operand(vm, &args[0], kind)?;
        let shift = args[1].as_i32()? as u32;
        let bits = match name {
            "op_LeftShift" => a.bits.wrapping_shl(shift),
            "op_RightShift" => {
                if kind == Kind::Signed {
                    a.signed().wrapping_shr(shift) as u128
                } else {
                    a.bits.wrapping_shr(shift)
                }
            }
            "op_UnsignedRightShift" => a.bits.wrapping_shr(shift),
            "RotateLeft" => a.bits.rotate_left(shift),
            "RotateRight" => a.bits.rotate_right(shift),
            _ => return Err(unsupported(e)),
        };
        return Ok(Some(value(vm, Number { kind, bits })));
    }
    if p == [own, own, own] && result == own && name == "Clamp" {
        let (a, min, max) = (
            operand(vm, &args[0], kind)?,
            operand(vm, &args[1], kind)?,
            operand(vm, &args[2], kind)?,
        );
        if kind == Kind::Half {
            let (x, lo, hi) = (a.float(), min.float(), max.float());
            if lo > hi {
                return Err(managed("System.ArgumentException", "min exceeds max").into());
            }
            return Ok(Some(value(
                vm,
                if x < lo {
                    min
                } else if x > hi {
                    max
                } else {
                    a
                },
            )));
        }
        if min.compare(max) == Ordering::Greater {
            return Err(managed("System.ArgumentException", "min exceeds max").into());
        }
        return Ok(Some(value(
            vm,
            if a.compare(min) == Ordering::Less {
                min
            } else if a.compare(max) == Ordering::Greater {
                max
            } else {
                a
            },
        )));
    }
    if kind == Kind::Half
        && name == "Round"
        && result == own
        && p.first().map(String::as_str) == Some(own)
    {
        let original = operand(vm, &args[0], kind)?;
        let number = original.float();
        let mut digits = 0;
        let mut rounding = 0;
        for (i, ty) in p.iter().enumerate().skip(1) {
            match ty.as_str() {
                "System.Int32" => digits = args[i].as_i32()?,
                "System.MidpointRounding" => rounding = args[i].as_i32()?,
                _ => return Err(unsupported(e)),
            }
        }
        if !(0..=6).contains(&digits) {
            return Err(managed("System.ArgumentOutOfRangeException", "digits").into());
        }
        if !(0..=4).contains(&rounding) {
            return Err(managed("System.ArgumentException", "mode").into());
        }
        if !number.is_finite() {
            return Ok(Some(value(
                vm,
                Number {
                    kind,
                    bits: u128::from(half::quiet(original.bits as u16)),
                },
            )));
        }
        let scale = 10f32.powi(digits);
        let scaled = number * scale;
        let rounded = match rounding {
            0 => scaled.round_ties_even(),
            1 => scaled.round(),
            2 => scaled.trunc(),
            3 => scaled.floor(),
            _ => scaled.ceil(),
        };
        return Ok(Some(value(
            vm,
            Number {
                kind,
                bits: u128::from(half::from_single(rounded / scale)),
            },
        )));
    }
    if kind == Kind::Half && name == "ScaleB" && p == [own, "System.Int32"] && result == own {
        let x = operand(vm, &args[0], kind)?.float();
        let n = args[1].as_i32()?;
        let result = if x == 0.0 || !x.is_finite() {
            x
        } else if n > 100 {
            f32::INFINITY.copysign(x)
        } else if n < -100 {
            0f32.copysign(x)
        } else {
            x * 2f32.powi(n)
        };
        return Ok(Some(value(
            vm,
            Number {
                kind,
                bits: u128::from(half::from_single(result)),
            },
        )));
    }
    Err(unsupported(e))
}
pub(super) fn bit_converter(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> VmResult<Option<Value>> {
    let Some((p, result)) = shape(vm, e, args)? else {
        return Err(unsupported(e));
    };
    if e.signature.has_this || !e.method_args.is_empty() {
        return Err(unsupported(e));
    }
    charge(vm, 1)?;
    match e.name.as_str() {
        "HalfToInt16Bits" | "HalfToUInt16Bits"
            if p == ["System.Half"]
                && result
                    == if e.name == "HalfToInt16Bits" {
                        "System.Int16"
                    } else {
                        "System.UInt16"
                    } =>
        {
            let bits = operand(vm, &args[0], Kind::Half)?.bits as u16;
            Ok(Some(Value::I32(if e.name == "HalfToInt16Bits" {
                i32::from(bits as i16)
            } else {
                i32::from(bits)
            })))
        }
        "Int16BitsToHalf" | "UInt16BitsToHalf"
            if result == "System.Half"
                && p == [if e.name == "Int16BitsToHalf" {
                    "System.Int16"
                } else {
                    "System.UInt16"
                }] =>
        {
            Ok(Some(value(
                vm,
                Number {
                    kind: Kind::Half,
                    bits: u128::from(args[0].as_i32()? as u16),
                },
            )))
        }
        _ => Err(unsupported(e)),
    }
}
