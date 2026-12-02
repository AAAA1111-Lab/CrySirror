//! Binary16 conversion uses explicit IEEE words, independent of host endian.
pub(super) fn to_single(bits: u16) -> f32 {
    let sign = (u32::from(bits & 0x8000)) << 16;
    let exponent = (bits >> 10) & 31;
    let fraction = bits & 1023;
    if exponent == 0 {
        if fraction == 0 {
            return f32::from_bits(sign);
        }
        let magnitude = f32::from(fraction) * f32::from_bits(103u32 << 23);
        return f32::from_bits(magnitude.to_bits() | sign);
    }
    if exponent == 31 {
        return f32::from_bits(
            sign | 0x7f80_0000
                | (u32::from(fraction) << 13)
                | if fraction != 0 { 0x0040_0000 } else { 0 },
        );
    }
    f32::from_bits(sign | ((u32::from(exponent) + 112) << 23) | (u32::from(fraction) << 13))
}
fn rounded(value: u64, shift: u32) -> u64 {
    if shift == 0 {
        return value;
    }
    if shift > 64 {
        return 0;
    }
    if shift == 64 {
        return u64::from(value > (1u64 << 63));
    }
    let whole = value >> shift;
    let tail = value & ((1u64 << shift) - 1);
    let half = 1u64 << (shift - 1);
    whole + u64::from(tail > half || tail == half && whole & 1 != 0)
}
pub(super) fn from_single(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 255) as i32;
    let fraction = bits & 0x7f_ffff;
    if exponent == 255 {
        return sign
            | 0x7c00
            | if fraction != 0 {
                ((fraction >> 13) as u16) | 0x0200
            } else {
                0
            };
    }
    let half_exponent = exponent - 127 + 15;
    if half_exponent >= 31 {
        return sign | 0x7c00;
    }
    if half_exponent < -10 {
        return sign;
    }
    let significand = u64::from(fraction | 0x80_0000);
    if half_exponent <= 0 {
        return sign | rounded(significand, (14 - half_exponent) as u32) as u16;
    }
    let whole = rounded(significand, 13);
    sign | ((((half_exponent - 1) as u16) << 10) + whole as u16)
}
pub(super) fn from_double(value: f64) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 48) & 0x8000) as u16;
    let exponent = ((bits >> 52) & 2047) as i32;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    if exponent == 2047 {
        return sign
            | 0x7c00
            | if fraction != 0 {
                ((fraction >> 42) as u16) | 0x0200
            } else {
                0
            };
    }
    let half_exponent = exponent - 1023 + 15;
    if half_exponent >= 31 {
        return sign | 0x7c00;
    }
    if half_exponent < -10 {
        return sign;
    }
    let significand = fraction | 0x0010_0000_0000_0000;
    if half_exponent <= 0 {
        return sign | rounded(significand, (43 - half_exponent) as u32) as u16;
    }
    sign | ((((half_exponent - 1) as u16) << 10) + rounded(significand, 42) as u16)
}
/// Decimal parsing rounds directly to binary16. A binary16 rounding boundary
/// is an integer multiple of 2^-25, so every boundary has a finite exact
/// decimal expansion fitting u128. Comparing decimal digits avoids both an
/// intermediate binary64 double rounding and a host floating-point parse.
pub(super) fn from_decimal(digits: &str, scale: i64, negative: bool) -> u16 {
    let digits = digits.trim_start_matches('0');
    let sign = if negative { 0x8000 } else { 0 };
    if digits.is_empty() {
        return sign;
    }
    fn units(bits: u16) -> u64 {
        if bits < 1024 {
            u64::from(bits)
        } else {
            u64::from(1024 + (bits & 1023)) << ((bits >> 10) - 1)
        }
    }
    fn compare(digits: &str, scale: i64, coefficient: u128) -> std::cmp::Ordering {
        let target = coefficient.to_string();
        let exponent = i64::try_from(digits.len())
            .unwrap_or(i64::MAX)
            .saturating_add(scale);
        let compared = exponent.cmp(&(target.len() as i64 - 25));
        if compared != std::cmp::Ordering::Equal {
            return compared;
        }
        for at in 0..digits.len().max(target.len()) {
            let left = digits.as_bytes().get(at).copied().unwrap_or(b'0');
            let right = target.as_bytes().get(at).copied().unwrap_or(b'0');
            if left != right {
                return left.cmp(&right);
            }
        }
        std::cmp::Ordering::Equal
    }
    let (mut low, mut high) = (0u16, 0x7c00u16);
    while low < high {
        let mid = low + (high - low) / 2;
        let midpoint = u128::from(units(mid) + units(mid + 1)) * 298023223876953125;
        match compare(digits, scale, midpoint) {
            std::cmp::Ordering::Greater => low = mid + 1,
            std::cmp::Ordering::Equal if mid & 1 != 0 => low = mid + 1,
            _ => high = mid,
        }
    }
    low | sign
}

pub(super) fn to_double(bits: u16) -> f64 {
    if bits & 0x7c00 == 0x7c00 {
        let fraction = u64::from(bits & 1023);
        return f64::from_bits(
            (u64::from(bits & 0x8000) << 48)
                | 0x7ff0_0000_0000_0000
                | (fraction << 42)
                | if fraction != 0 {
                    0x0008_0000_0000_0000
                } else {
                    0
                },
        );
    }
    f64::from(to_single(bits))
}

pub(super) fn quiet(bits: u16) -> u16 {
    if bits & 0x7fff > 0x7c00 {
        bits | 0x0200
    } else {
        bits
    }
}
