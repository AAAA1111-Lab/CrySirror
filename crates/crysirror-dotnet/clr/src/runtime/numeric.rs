//! CLI numeric semantics. Guest arithmetic never uses overflowing Rust
//! arithmetic or an unchecked divide. Native integers follow the host width.
use crate::value::Value;
use crate::{Error, Result};

/// CoreCLR 8 scalar hashes. Host native integers use the explicitly selected
/// host width; this is not the old .NET Framework native-integer hash profile.
pub(super) fn scalar_hash(token: u32, value: &Value) -> Result<i32> {
    Ok(match token {
        2 => i32::from(value.as_i32()? != 0),
        3 => {
            let unit = value.as_i32()? as u16 as u32;
            (unit | unit << 16) as i32
        }
        4 => value.as_i32()? as i8 as i32,
        5 => value.as_i32()? as u8 as i32,
        6 => value.as_i32()? as i16 as i32,
        7 => value.as_i32()? as u16 as i32,
        8 | 9 => value.as_i32()?,
        10 | 11 => {
            let bits = value.as_i64()? as u64;
            (bits as u32 ^ (bits >> 32) as u32) as i32
        }
        12 => {
            let Value::F32(number) = value else {
                return Err(Error::InvalidProgram("Single hash payload".into()));
            };
            if *number == 0.0 {
                0
            } else if number.is_nan() {
                0x7f80_0000
            } else {
                number.to_bits() as i32
            }
        }
        13 => {
            let Value::F64(number) = value else {
                return Err(Error::InvalidProgram("Double hash payload".into()));
            };
            let bits = if *number == 0.0 {
                0
            } else if number.is_nan() {
                0x7ff0_0000_0000_0000
            } else {
                number.to_bits()
            };
            (bits as u32 ^ (bits >> 32) as u32) as i32
        }
        24 | 25 => {
            let Value::NativeInt(number) = value else {
                return Err(Error::InvalidProgram("native integer hash payload".into()));
            };
            let bits = *number as usize as u64;
            if usize::BITS == 64 {
                (bits as u32 ^ (bits >> 32) as u32) as i32
            } else {
                bits as i32
            }
        }
        _ => return Err(Error::Unsupported("scalar hash storage".into())),
    })
}

/// Default primitive comparison, shared by scalar CompareTo and generic
/// comparers. Floating NaNs compare equal and sort before every non-NaN.
pub(super) fn scalar_compare(
    token: u32,
    left: &Value,
    right: &Value,
) -> Result<Option<std::cmp::Ordering>> {
    use std::cmp::Ordering;
    Ok(Some(match token {
        2..=8 => left.as_i32()?.cmp(&right.as_i32()?),
        9 => (left.as_i32()? as u32).cmp(&(right.as_i32()? as u32)),
        10 => left.as_i64()?.cmp(&right.as_i64()?),
        11 => (left.as_i64()? as u64).cmp(&(right.as_i64()? as u64)),
        12 | 13 => {
            let number = |v: &Value| -> Result<f64> {
                match v {
                    Value::F32(n) => Ok(f64::from(*n)),
                    Value::F64(n) => Ok(*n),
                    _ => Err(Error::InvalidProgram("floating comparison operand".into())),
                }
            };
            let a = number(left)?;
            let b = number(right)?;
            if a.is_nan() {
                if b.is_nan() {
                    Ordering::Equal
                } else {
                    Ordering::Less
                }
            } else if b.is_nan() {
                Ordering::Greater
            } else {
                a.partial_cmp(&b).unwrap()
            }
        }
        24 | 25 => {
            let (Value::NativeInt(a), Value::NativeInt(b)) = (left, right) else {
                return Err(Error::InvalidProgram(
                    "native integer comparison operand".into(),
                ));
            };
            if token == 25 {
                (*a as usize).cmp(&(*b as usize))
            } else {
                a.cmp(b)
            }
        }
        _ => return Ok(None),
    }))
}

fn invalid(op: u16, kinds: &str) -> Error {
    Error::InvalidProgram(format!("numeric opcode 0x{op:04x} does not accept {kinds}"))
}
fn overflow() -> Error {
    Error::Managed {
        type_name: "System.OverflowException".into(),
        message: "Arithmetic operation resulted in an overflow.".into(),
        stack_trace: Vec::new(),
    }
}
fn divide_zero() -> Error {
    Error::Managed {
        type_name: "System.DivideByZeroException".into(),
        message: "Attempted to divide by zero.".into(),
        stack_trace: Vec::new(),
    }
}

macro_rules! integer_ops {
    ($name:ident,$signed:ty,$unsigned:ty,$variant:ident) => {
        fn $name(op: u16, a: $signed, b: $signed) -> Result<Value> {
            let value = match op {
                0x58 => a.wrapping_add(b),
                0x59 => a.wrapping_sub(b),
                0x5a => a.wrapping_mul(b),
                0x5b => {
                    if b == 0 {
                        return Err(divide_zero());
                    }
                    a.checked_div(b).ok_or_else(overflow)?
                }
                0x5c => {
                    if b == 0 {
                        return Err(divide_zero());
                    }
                    ((a as $unsigned) / (b as $unsigned)) as $signed
                }
                0x5d => {
                    if b == 0 {
                        return Err(divide_zero());
                    }
                    // Matches the Mono/x86 overflow case without a Rust panic.
                    a.checked_rem(b).ok_or_else(overflow)?
                }
                0x5e => {
                    if b == 0 {
                        return Err(divide_zero());
                    }
                    ((a as $unsigned) % (b as $unsigned)) as $signed
                }
                0x5f => a & b,
                0x60 => a | b,
                0x61 => a ^ b,
                0xd6 => a.checked_add(b).ok_or_else(overflow)?,
                0xd7 => (a as $unsigned)
                    .checked_add(b as $unsigned)
                    .ok_or_else(overflow)? as $signed,
                0xd8 => a.checked_mul(b).ok_or_else(overflow)?,
                0xd9 => (a as $unsigned)
                    .checked_mul(b as $unsigned)
                    .ok_or_else(overflow)? as $signed,
                0xda => a.checked_sub(b).ok_or_else(overflow)?,
                0xdb => (a as $unsigned)
                    .checked_sub(b as $unsigned)
                    .ok_or_else(overflow)? as $signed,
                _ => return Err(invalid(op, stringify!($signed))),
            };
            Ok(Value::$variant(value))
        }
    };
}
integer_ops!(int32, i32, u32, I32);
integer_ops!(int64, i64, u64, I64);
integer_ops!(native, isize, usize, NativeInt);

fn float64(op: u16, a: f64, b: f64) -> Result<Value> {
    Ok(Value::F64(match op {
        0x58 => a + b,
        0x59 => a - b,
        0x5a => a * b,
        0x5b => a / b,
        0x5d => a % b,
        _ => return Err(invalid(op, "floating-point operands")),
    }))
}

fn shift(op: u16, a: Value, b: Value) -> Result<Value> {
    let count = match b {
        Value::I32(n) => n as u32,
        Value::NativeInt(n) => n as u32,
        other => return Err(invalid(op, other.kind())),
    };
    Ok(match a {
        Value::I32(n) => Value::I32(match op {
            0x62 => n.wrapping_shl(count),
            0x63 => n.wrapping_shr(count),
            0x64 => (n as u32).wrapping_shr(count) as i32,
            _ => return Err(invalid(op, "shift")),
        }),
        Value::I64(n) => Value::I64(match op {
            0x62 => n.wrapping_shl(count),
            0x63 => n.wrapping_shr(count),
            0x64 => (n as u64).wrapping_shr(count) as i64,
            _ => return Err(invalid(op, "shift")),
        }),
        Value::NativeInt(n) => Value::NativeInt(match op {
            0x62 => n.wrapping_shl(count),
            0x63 => n.wrapping_shr(count),
            0x64 => (n as usize).wrapping_shr(count) as isize,
            _ => return Err(invalid(op, "shift")),
        }),
        other => return Err(invalid(op, other.kind())),
    })
}

pub(super) fn binary(op: u16, a: Value, b: Value) -> Result<Value> {
    if matches!(op, 0x62..=0x64) {
        return shift(op, a, b);
    }
    match (a, b) {
        (Value::I32(a), Value::I32(b)) => int32(op, a, b),
        (Value::I64(a), Value::I64(b)) => int64(op, a, b),
        (Value::NativeInt(a), Value::NativeInt(b)) => native(op, a, b),
        (Value::NativeInt(a), Value::I32(b)) => native(op, a, b as isize),
        (Value::I32(a), Value::NativeInt(b)) => native(op, a as isize, b),
        (Value::F32(a), Value::F32(b)) => float64(op, f64::from(a), f64::from(b)),
        (Value::F32(a), Value::F64(b)) => float64(op, f64::from(a), b),
        (Value::F64(a), Value::F32(b)) => float64(op, a, f64::from(b)),
        (Value::F64(a), Value::F64(b)) => float64(op, a, b),
        (a, b) => Err(invalid(op, &format!("{} and {}", a.kind(), b.kind()))),
    }
}

pub(super) fn unary(op: u16, v: Value) -> Result<Value> {
    Ok(match (op, v) {
        (0x65, Value::I32(n)) => Value::I32(n.wrapping_neg()),
        (0x65, Value::I64(n)) => Value::I64(n.wrapping_neg()),
        (0x65, Value::NativeInt(n)) => Value::NativeInt(n.wrapping_neg()),
        (0x65, Value::F32(n)) => Value::F32(-n),
        (0x65, Value::F64(n)) => Value::F64(-n),
        (0x66, Value::I32(n)) => Value::I32(!n),
        (0x66, Value::I64(n)) => Value::I64(!n),
        (0x66, Value::NativeInt(n)) => Value::NativeInt(!n),
        (op, v) => return Err(invalid(op, v.kind())),
    })
}

macro_rules! compare_int {
    ($op:expr,$a:expr,$b:expr,$unsigned:ty) => {
        match $op {
            0xfe01 => $a == $b,
            0xfe02 => $a > $b,
            0xfe03 => ($a as $unsigned) > ($b as $unsigned),
            0xfe04 => $a < $b,
            0xfe05 => ($a as $unsigned) < ($b as $unsigned),
            _ => return Err(invalid($op, "integer comparison")),
        }
    };
}
fn compare_float(op: u16, a: f64, b: f64) -> Result<bool> {
    Ok(match op {
        0xfe01 => a == b,
        0xfe02 => a > b,
        0xfe03 => a > b || a.is_nan() || b.is_nan(),
        0xfe04 => a < b,
        0xfe05 => a < b || a.is_nan() || b.is_nan(),
        _ => return Err(invalid(op, "floating-point comparison")),
    })
}

pub(super) fn compare(op: u16, a: &Value, b: &Value) -> Result<bool> {
    Ok(match (a, b) {
        (Value::I32(a), Value::I32(b)) => compare_int!(op, *a, *b, u32),
        (Value::I64(a), Value::I64(b)) => compare_int!(op, *a, *b, u64),
        (Value::NativeInt(a), Value::NativeInt(b)) => compare_int!(op, *a, *b, usize),
        (Value::NativeInt(a), Value::I32(b)) => compare_int!(op, *a, *b as isize, usize),
        (Value::I32(a), Value::NativeInt(b)) => compare_int!(op, *a as isize, *b, usize),
        (Value::F32(a), Value::F32(b)) => return compare_float(op, f64::from(*a), f64::from(*b)),
        (Value::F32(a), Value::F64(b)) => return compare_float(op, f64::from(*a), *b),
        (Value::F64(a), Value::F32(b)) => return compare_float(op, *a, f64::from(*b)),
        (Value::F64(a), Value::F64(b)) => return compare_float(op, *a, *b),
        (Value::Null, Value::Null) => match op {
            0xfe01 => true,
            0xfe03 | 0xfe05 => false,
            _ => return Err(invalid(op, "object reference ordering")),
        },
        (Value::Object(a), Value::Object(b)) if op == 0xfe01 => a == b,
        (Value::Object(_), Value::Null) => match op {
            0xfe01 | 0xfe05 => false,
            0xfe03 => true,
            _ => return Err(invalid(op, "object reference ordering")),
        },
        (Value::Null, Value::Object(_)) => match op {
            0xfe01 | 0xfe03 => false,
            0xfe05 => true,
            _ => return Err(invalid(op, "object reference ordering")),
        },
        (Value::ByRef(a), Value::ByRef(b)) if op == 0xfe01 => a == b,
        (Value::MethodPtr(a), Value::MethodPtr(b)) if op == 0xfe01 => a == b,
        (a, b) => return Err(invalid(op, &format!("{} and {}", a.kind(), b.kind()))),
    })
}

#[derive(Clone, Copy)]
enum Target {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    I,
    U,
}
impl Target {
    fn bits(self) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::I64 | Self::U64 => 64,
            Self::I | Self::U => isize::BITS,
        }
    }
    fn unsigned(self) -> bool {
        matches!(self, Self::U8 | Self::U16 | Self::U32 | Self::U64 | Self::U)
    }
    fn value(self, n: u128) -> Value {
        match self {
            Self::I8 => Value::I32(n as i8 as i32),
            Self::U8 => Value::I32(n as u8 as i32),
            Self::I16 => Value::I32(n as i16 as i32),
            Self::U16 => Value::I32(n as u16 as i32),
            Self::I32 | Self::U32 => Value::I32(n as i32),
            Self::I64 | Self::U64 => Value::I64(n as i64),
            Self::I | Self::U => Value::NativeInt(n as isize),
        }
    }
}

#[derive(Clone, Copy)]
enum Number {
    Int { signed: i128, unsigned: u128 },
    Float(f64),
}
fn number(v: &Value, op: u16) -> Result<Number> {
    Ok(match v {
        Value::I32(n) => Number::Int {
            signed: i128::from(*n),
            unsigned: u128::from(*n as u32),
        },
        Value::I64(n) => Number::Int {
            signed: i128::from(*n),
            unsigned: u128::from(*n as u64),
        },
        Value::NativeInt(n) => Number::Int {
            signed: *n as i128,
            unsigned: *n as usize as u128,
        },
        Value::F32(n) => Number::Float(f64::from(*n)),
        Value::F64(n) => Number::Float(*n),
        other => return Err(invalid(op, other.kind())),
    })
}

fn checked_integer(target: Target, source: Number, input_unsigned: bool) -> Result<Value> {
    let bits = target.bits();
    let (minimum, exclusive_maximum) = if target.unsigned() {
        (0, 1i128 << bits)
    } else {
        (-(1i128 << (bits - 1)), 1i128 << (bits - 1))
    };
    let n = match source {
        Number::Int { signed, unsigned } => {
            if input_unsigned {
                unsigned as i128
            } else {
                signed
            }
        }
        Number::Float(n) => {
            let truncated = n.trunc();
            // Using an exclusive power-of-two upper bound avoids rounding
            // i64::MAX/u64::MAX up when represented by f64.
            if !truncated.is_finite()
                || truncated < minimum as f64
                || truncated >= exclusive_maximum as f64
            {
                return Err(overflow());
            }
            truncated as i128
        }
    };
    if n < minimum || n >= exclusive_maximum {
        return Err(overflow());
    }
    Ok(target.value(n as u128))
}

fn unchecked_integer(target: Target, source: Number) -> Value {
    let bits = match source {
        Number::Int { signed, unsigned } => {
            if target.unsigned() {
                unsigned
            } else {
                signed as u128
            }
        }
        Number::Float(n) => {
            // ECMA leaves overflowing unchecked float-to-integer conversion
            // unspecified. This implementation saturates at the destination
            // bounds (NaN -> zero); conversions in range truncate toward zero.
            if n.is_nan() {
                0
            } else if target.unsigned() {
                let maximum = (1u128 << target.bits()) - 1;
                if n <= 0.0 {
                    0
                } else if n >= (1u128 << target.bits()) as f64 {
                    maximum
                } else {
                    n.trunc() as u128
                }
            } else {
                let minimum = -(1i128 << (target.bits() - 1));
                let exclusive_maximum = 1i128 << (target.bits() - 1);
                if n <= minimum as f64 {
                    minimum as u128
                } else if n >= exclusive_maximum as f64 {
                    (exclusive_maximum - 1) as u128
                } else {
                    (n.trunc() as i128) as u128
                }
            }
        }
    };
    target.value(bits)
}

pub(super) fn convert(op: u16, v: Value) -> Result<Value> {
    let source = number(&v, op)?;
    if matches!(op, 0x6b | 0x6c | 0x76) {
        let value = match source {
            Number::Int { signed, unsigned } => {
                if op == 0x76 {
                    unsigned as f64
                } else {
                    signed as f64
                }
            }
            Number::Float(n) if op != 0x76 => n,
            _ => return Err(invalid(op, "float source for conv.r.un")),
        };
        return Ok(if op == 0x6b {
            Value::F32(value as f32)
        } else {
            Value::F64(value)
        });
    }
    use Target::*;
    let (target, checked, input_unsigned) = match op {
        0x67 => (I8, false, false),
        0x68 => (I16, false, false),
        0x69 => (I32, false, false),
        0x6a => (I64, false, false),
        0x6d => (U32, false, false),
        0x6e => (U64, false, false),
        0xd1 => (U16, false, false),
        0xd2 => (U8, false, false),
        0xd3 => (I, false, false),
        0xe0 => (U, false, false),
        0x82 => (I8, true, true),
        0x83 => (I16, true, true),
        0x84 => (I32, true, true),
        0x85 => (I64, true, true),
        0x86 => (U8, true, true),
        0x87 => (U16, true, true),
        0x88 => (U32, true, true),
        0x89 => (U64, true, true),
        0x8a => (I, true, true),
        0x8b => (U, true, true),
        0xb3 => (I8, true, false),
        0xb4 => (U8, true, false),
        0xb5 => (I16, true, false),
        0xb6 => (U16, true, false),
        0xb7 => (I32, true, false),
        0xb8 => (U32, true, false),
        0xb9 => (I64, true, false),
        0xba => (U64, true, false),
        0xd4 => (I, true, false),
        0xd5 => (U, true, false),
        _ => return Err(invalid(op, "conversion")),
    };
    if input_unsigned && matches!(source, Number::Float(_)) {
        return Err(invalid(
            op,
            "floating-point input to unsigned-source conversion",
        ));
    }
    if checked {
        checked_integer(target, source, input_unsigned)
    } else {
        Ok(unchecked_integer(target, source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn exception(result: Result<Value>, name: &str) {
        assert!(matches!(result,Err(Error::Managed{type_name,..}) if type_name==name));
    }
    #[test]
    fn platform_native_integer_arithmetic_and_shifts_follow_pointer_width() {
        assert_eq!(
            binary(0x58, Value::NativeInt(isize::MAX), Value::I32(1)).unwrap(),
            Value::NativeInt(isize::MIN)
        );
        exception(
            binary(0xd6, Value::NativeInt(isize::MAX), Value::I32(1)),
            "System.OverflowException",
        );
        assert_eq!(
            binary(0x64, Value::NativeInt(-2), Value::I32(1)).unwrap(),
            Value::NativeInt(isize::MAX)
        );
        assert_eq!(
            binary(0x62, Value::NativeInt(3), Value::I32(isize::BITS as i32)).unwrap(),
            Value::NativeInt(3)
        );
        assert!(compare(0xfe04, &Value::NativeInt(-1), &Value::I32(0)).unwrap());
        assert!(compare(0xfe03, &Value::NativeInt(-1), &Value::I32(0)).unwrap());
        assert_eq!(convert(0xd3, Value::I32(-1)).unwrap(), Value::NativeInt(-1));
        assert_eq!(
            convert(0xe0, Value::I32(-1)).unwrap(),
            Value::NativeInt(u32::MAX as usize as isize)
        );
    }

    #[test]
    fn platform_native_checked_conversions_use_destination_width() {
        let large = i64::from(i32::MAX) + 1;
        if isize::BITS == 32 {
            exception(convert(0xd4, Value::I64(large)), "System.OverflowException");
            exception(convert(0x8b, Value::I64(-1)), "System.OverflowException");
        } else {
            assert_eq!(
                convert(0xd4, Value::I64(large)).unwrap(),
                Value::NativeInt(large as isize)
            );
            assert_eq!(convert(0x8b, Value::I64(-1)).unwrap(), Value::NativeInt(-1));
        }
        assert_eq!(
            convert(0xd5, Value::I64(u32::MAX as i64)).unwrap(),
            Value::NativeInt(u32::MAX as usize as isize)
        );
        exception(convert(0xd5, Value::I64(-1)), "System.OverflowException");
        exception(
            convert(0xd4, Value::F64(2f64.powi(isize::BITS as i32 - 1))),
            "System.OverflowException",
        );
        exception(
            convert(0xd5, Value::F64(2f64.powi(usize::BITS as i32))),
            "System.OverflowException",
        );
        assert_eq!(
            scalar_hash(24, &Value::NativeInt(-1)).unwrap(),
            if usize::BITS == 64 { 0 } else { -1 }
        );
    }
    #[test]
    fn wrapping_and_checked_arithmetic_differ() {
        assert_eq!(
            binary(0x58, Value::I32(i32::MAX), Value::I32(1)).unwrap(),
            Value::I32(i32::MIN)
        );
        assert_eq!(
            unary(0x65, Value::I64(i64::MIN)).unwrap(),
            Value::I64(i64::MIN)
        );
        exception(
            binary(0xd6, Value::I32(i32::MAX), Value::I32(1)),
            "System.OverflowException",
        );
        assert_eq!(
            binary(0xd7, Value::I32(i32::MAX), Value::I32(1)).unwrap(),
            Value::I32(i32::MIN)
        );
        exception(
            binary(0xd7, Value::I32(-1), Value::I32(1)),
            "System.OverflowException",
        );
        exception(
            binary(0xdb, Value::I64(0), Value::I64(1)),
            "System.OverflowException",
        );
        exception(
            binary(0xd8, Value::I64(i64::MAX), Value::I64(2)),
            "System.OverflowException",
        );
    }
    #[test]
    fn div_rem_and_shift_cannot_panic() {
        exception(
            binary(0x5b, Value::I32(4), Value::I32(0)),
            "System.DivideByZeroException",
        );
        exception(
            binary(0x5b, Value::I64(i64::MIN), Value::I64(-1)),
            "System.OverflowException",
        );
        exception(
            binary(0x5d, Value::I32(i32::MIN), Value::I32(-1)),
            "System.OverflowException",
        );
        assert_eq!(
            binary(0x5c, Value::I32(-1), Value::I32(2)).unwrap(),
            Value::I32(i32::MAX)
        );
        assert_eq!(
            binary(0x5d, Value::I32(-5), Value::I32(3)).unwrap(),
            Value::I32(-2)
        );
        assert_eq!(
            binary(0x62, Value::I32(3), Value::I32(33)).unwrap(),
            Value::I32(6)
        );
        assert_eq!(
            binary(0x63, Value::I32(-2), Value::I32(1)).unwrap(),
            Value::I32(-1)
        );
        assert_eq!(
            binary(0x64, Value::I32(-2), Value::I32(1)).unwrap(),
            Value::I32(i32::MAX)
        );
        assert_eq!(
            binary(0x62, Value::I64(1), Value::I32(-1)).unwrap(),
            Value::I64(i64::MIN)
        );
    }
    #[test]
    fn float_unordered_and_infinity_are_cli_values() {
        let nan = Value::F64(f64::NAN);
        assert!(!compare(0xfe01, &nan, &nan).unwrap());
        assert!(!compare(0xfe02, &nan, &Value::F64(1.0)).unwrap());
        assert!(compare(0xfe03, &nan, &Value::F64(1.0)).unwrap());
        assert!(compare(0xfe05, &Value::F64(1.0), &nan).unwrap());
        assert_eq!(
            binary(0x5b, Value::F64(1.0), Value::F64(0.0)).unwrap(),
            Value::F64(f64::INFINITY)
        );
        assert!(
            matches!(binary(0x5d,Value::F64(1.0),Value::F64(0.0)).unwrap(),Value::F64(n) if n.is_nan())
        );
        assert!(binary(0x5c, Value::F64(1.0), Value::F64(2.0)).is_err());
    }
    #[test]
    fn conversion_signedness_and_precision_boundaries() {
        assert_eq!(convert(0x6a, Value::I32(-1)).unwrap(), Value::I64(-1));
        assert_eq!(
            convert(0x6e, Value::I32(-1)).unwrap(),
            Value::I64(u32::MAX as i64)
        );
        assert_eq!(convert(0x67, Value::I32(255)).unwrap(), Value::I32(-1));
        assert_eq!(convert(0xd2, Value::I32(-1)).unwrap(), Value::I32(255));
        assert_eq!(
            convert(0x85, Value::I32(-1)).unwrap(),
            Value::I64(u32::MAX as i64)
        );
        exception(convert(0xba, Value::I32(-1)), "System.OverflowException");
        exception(convert(0x84, Value::I32(-1)), "System.OverflowException");
        assert_eq!(convert(0x89, Value::I64(-1)).unwrap(), Value::I64(-1));
        exception(
            convert(0xb9, Value::F64(9223372036854775808.0)),
            "System.OverflowException",
        );
        exception(
            convert(0xba, Value::F64(18446744073709551616.0)),
            "System.OverflowException",
        );
        exception(
            convert(0xb7, Value::F64(f64::NAN)),
            "System.OverflowException",
        );
        assert_eq!(convert(0xb4, Value::F64(-0.5)).unwrap(), Value::I32(0));
        assert_eq!(convert(0xb3, Value::F64(-128.9)).unwrap(), Value::I32(-128));
        assert_eq!(
            convert(0x76, Value::I32(-1)).unwrap(),
            Value::F64(u32::MAX as f64)
        );
        assert!(matches!(
            convert(0x84, Value::F64(1.0)),
            Err(Error::InvalidProgram(_))
        ));
    }
    #[test]
    fn reference_comparisons_use_identity() {
        let a = crate::value::ObjectRef {
            heap_id: 1,
            slot: 2,
            generation: 3,
        };
        let b = crate::value::ObjectRef { generation: 4, ..a };
        assert!(compare(0xfe01, &Value::Object(a), &Value::Object(a)).unwrap());
        assert!(!compare(0xfe01, &Value::Object(a), &Value::Object(b)).unwrap());
        assert!(compare(0xfe03, &Value::Object(a), &Value::Null).unwrap());
        assert!(compare(0xfe02, &Value::Object(a), &Value::Object(b)).is_err());
    }
    #[test]
    fn boundary_matrix_has_no_native_arithmetic_panics() {
        let values = [
            i64::MIN,
            i32::MIN as i64,
            -1,
            0,
            1,
            i32::MAX as i64,
            i64::MAX,
        ];
        let operations = [
            0x58, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60, 0x61, 0xd6, 0xd7, 0xd8, 0xd9,
            0xda, 0xdb,
        ];
        for a in values {
            for b in values {
                for op in operations {
                    assert!(
                        std::panic::catch_unwind(|| binary(op, Value::I64(a), Value::I64(b)))
                            .is_ok()
                    );
                    assert!(std::panic::catch_unwind(|| binary(
                        op,
                        Value::I32(a as i32),
                        Value::I32(b as i32)
                    ))
                    .is_ok());
                }
            }
        }
        let conversions = [
            0x67, 0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x76, 0x82, 0x83, 0x84, 0x85, 0x86,
            0x87, 0x88, 0x89, 0x8a, 0x8b, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xd1,
            0xd2, 0xd3, 0xd4, 0xd5, 0xe0,
        ];
        for op in conversions {
            for n in [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                -0.5,
                -1.0,
                0.0,
                1.0,
                f64::MAX,
            ] {
                assert!(std::panic::catch_unwind(|| convert(op, Value::F64(n))).is_ok());
            }
        }
    }
}
