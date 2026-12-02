//! Selected CoreCLR 8 binary floating-point conversion contract.
//!
//! These conversion rules deliberately retain that runtime's 7/15-digit input
//! quantization and split-word output rounding. They are not the newer .NET 11
//! exact-input/nearest-output contract. See docs/DECIMAL_BINARY.md and the pinned
//! MIT-licensed reference source in validation/dev16/development/decimal-binary.
//! Arithmetic uses fixed-width values and numeric bit extraction, never native
//! byte order, pointer width, host formatting, libc rounding, or host services.
use super::*;

// Independently rounded binary64 literals. Repeated multiplication or powi would
// introduce extra rounding and need not equal the reference's stored constants.
const POWERS: [f64; 29] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23, 1e24, 1e25, 1e26, 1e27, 1e28,
];

pub(super) fn from_single(value: f32) -> Result<Decimal> {
    from_binary(
        f64::from(value),
        ((value.to_bits() >> 23) & 255) as i32 - 126,
        6,
    )
}

pub(super) fn from_double(value: f64) -> Result<Decimal> {
    from_binary(value, ((value.to_bits() >> 52) & 2047) as i32 - 1022, 14)
}

fn from_binary(value: f64, exponent: i32, fractional_digits: i32) -> Result<Decimal> {
    // The smallest nonzero Decimal is 10^-28. Even after maximal scaling,
    // smaller binary exponents cannot reach the midpoint needed to round up.
    if exponent < -94 {
        return Ok(Decimal::ZERO);
    }
    // Includes every NaN and infinity, before any float-to-integer cast.
    if exponent > 96 {
        return Err(overflow());
    }
    let negative = value < 0.0;
    let mut magnitude = value.abs();
    // floor(exponent * log10(2)); the fixed-point estimate is sufficient over
    // this bounded exponent interval and matches the selected CLR contract.
    let mut scale = fractional_digits - ((exponent * 19728) >> 16);
    let lower = POWERS[fractional_digits as usize];
    if scale >= 0 {
        scale = scale.min(28);
        magnitude *= POWERS[scale as usize];
    } else if scale != -1 || magnitude >= lower * 10.0 {
        magnitude /= POWERS[(-scale) as usize];
    } else {
        scale = 0;
    }
    if magnitude < lower && scale < 28 {
        magnitude *= 10.0;
        scale += 1;
    }
    // magnitude is finite, nonnegative, and below 10^15. Its integer part fits
    // exactly in binary64, so subtracting it obtains the midpoint without loss.
    let mut coefficient = u128::from(magnitude as u64);
    let remainder = magnitude - coefficient as f64;
    if remainder > 0.5 || remainder == 0.5 && coefficient & 1 != 0 {
        coefficient += 1;
    }
    if coefficient == 0 {
        return Ok(Decimal::ZERO);
    }
    if scale < 0 {
        coefficient *= 10u128.pow((-scale) as u32);
        scale = 0;
    } else {
        // Restrict reduction to the selected number of fractional digits.
        // A rounding carry can create 10^7/10^15; one trailing zero then remains
        // observable, just as in the reference representation contract.
        let mut reduction = scale.min(fractional_digits);
        while reduction > 0 && coefficient % 10 == 0 {
            coefficient /= 10;
            scale -= 1;
            reduction -= 1;
        }
    }
    if coefficient > MAX {
        return Err(overflow());
    }
    Ok(Decimal {
        coefficient,
        scale: scale as u32,
        negative,
    })
}

pub(super) fn to_double(value: Decimal) -> f64 {
    // Preserve CoreCLR 8's ordered low64/high32 conversions and division. A
    // direct u128->f64 conversion or an exact rational conversion can differ.
    let low = value.coefficient as u64 as f64;
    let high = (value.coefficient >> 64) as u32 as f64;
    let magnitude = (low + high * 18_446_744_073_709_551_616.0) / POWERS[value.scale as usize];
    if value.negative {
        -magnitude
    } else {
        magnitude
    }
}

pub(super) fn boxed_float(vm: &Runtime, value: &Value) -> Result<Option<Value>> {
    let value = vm.deref(value)?;
    Ok(match value {
        Value::F32(_) | Value::F64(_) => Some(value),
        Value::Object(object) => match vm.heap.get(object)? {
            ObjectData::Boxed { ty, value }
                if *ty == TypeHandle::builtin(12) && matches!(value, Value::F32(_))
                    || *ty == TypeHandle::builtin(13) && matches!(value, Value::F64(_)) =>
            {
                Some(value.clone())
            }
            _ => None,
        },
        _ => None,
    })
}

pub(super) fn primitive_to_decimal(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
) -> Option<VmResult<Option<Value>>> {
    if e.name != "ToDecimal"
        || !e.signature.has_this
        || !matches!(
            owner,
            "System.Single" | "System.Double" | "System.IConvertible"
        )
    {
        return None;
    }
    let receiver = match args.first().map(|v| boxed_float(vm, v)).transpose() {
        Ok(Some(Some(value))) => value,
        Ok(_) => return None,
        Err(error) => return Some(Err(error.into())),
    };
    Some((|| {
        let provider = vm.builtin_type("System.IFormatProvider");
        let decimal = vm.builtin_type(NAME);
        if !e.owner.generic_args.is_empty()
            || !vm.async_signature_shape(e, args, true, 0, &[provider], &decimal)
            || owner == "System.Single" && !matches!(receiver, Value::F32(_))
            || owner == "System.Double" && !matches!(receiver, Value::F64(_))
        {
            return Err(unsupported(e));
        }
        vm.decimal_charge(1)?;
        let result = match receiver {
            Value::F32(value) => from_single(value)?,
            Value::F64(value) => from_double(value)?,
            _ => unreachable!(),
        };
        Ok(Some(vm.decimal_value(result)))
    })())
}
