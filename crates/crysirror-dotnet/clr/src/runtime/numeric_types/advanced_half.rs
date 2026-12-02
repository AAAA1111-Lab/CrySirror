//! Remaining Half functions use the selected Single evaluation sequence.
use super::*;

const NAN: f32 = f32::from_bits(0xffc0_0000);
const PI: f32 = std::f32::consts::PI;

fn quiet(x: f32) -> f32 { f32::from_bits(x.to_bits() | 0x0040_0000) }
fn add(x: f32, y: f32) -> f32 {
    if y.is_nan() { quiet(y) } else if x.is_nan() { quiet(x) }
    else { let result = x + y; if result.is_nan() { NAN } else { result } }
}
fn multiply(x: f32, y: f32) -> f32 {
    if y.is_nan() { quiet(y) } else if x.is_nan() { quiet(x) }
    else { let result = x * y; if result.is_nan() { NAN } else { result } }
}
fn natural_log(x: f32) -> f32 {
    if x < 0.0 { f32::from_bits(0x7fc0_0000) } else { x.ln() }
}

fn sin_pi(x: f32) -> f32 {
    if !x.is_finite() { return NAN; }
    let a = x.abs();
    if a <= 0.25 {
        let y = x * PI;
        return if a >= 0.0078125 { y.sin() } else if a >= 0.0001220703125 { y - ((y * y) * y) * (1.0 / 6.0) } else { y };
    }
    let integer = a as i32;
    let fraction = a - integer as f32;
    let sign = if (x < 0.0) ^ (integer & 1 != 0) { -1.0 } else { 1.0 };
    if fraction == 0.0 { return x * 0.0; }
    sign * if fraction <= 0.25 { (fraction * PI).sin() }
    else if fraction < 0.5 { ((0.5 - fraction) * PI).cos() }
    else if fraction == 0.5 { 1.0 }
    else if fraction <= 0.75 { ((fraction - 0.5) * PI).cos() }
    else { ((1.0 - fraction) * PI).sin() }
}
fn cos_pi(x: f32) -> f32 {
    if !x.is_finite() { return NAN; }
    let a = x.abs();
    if a <= 0.25 {
        let y = x * PI;
        return if a >= 0.0078125 { y.cos() } else if a >= 0.0001220703125 { 1.0 - (y * y) * 0.5 } else { 1.0 };
    }
    let integer = a as i32;
    let fraction = a - integer as f32;
    let sign = if integer & 1 != 0 { -1.0 } else { 1.0 };
    if fraction == 0.0 { return sign; }
    if fraction == 0.5 { return 0.0; }
    if fraction <= 0.25 { sign * (fraction * PI).cos() }
    else if fraction < 0.5 { sign * ((0.5 - fraction) * PI).sin() }
    else if fraction <= 0.75 { -sign * ((fraction - 0.5) * PI).sin() }
    else { -sign * ((1.0 - fraction) * PI).cos() }
}
fn tan_pi(x: f32) -> f32 {
    if !x.is_finite() { return NAN; }
    let a = x.abs();
    if a <= 0.25 {
        let y = x * PI;
        return if a >= 0.0078125 { y.tan() } else if a >= 0.0001220703125 { y + ((y * y) * y) * (1.0 / 3.0) } else { y };
    }
    let integer = a as i32;
    let fraction = a - integer as f32;
    let sign = if x > 0.0 { 1.0 } else { -1.0 };
    if fraction == 0.0 { return sign * if integer & 1 != 0 { -0.0 } else { 0.0 }; }
    if fraction == 0.5 { return sign * if integer & 1 != 0 { f32::NEG_INFINITY } else { f32::INFINITY }; }
    if fraction <= 0.25 { sign * (fraction * PI).tan() }
    else if fraction < 0.5 { sign / ((0.5 - fraction) * PI).tan() }
    else if fraction <= 0.75 { -sign / ((fraction - 0.5) * PI).tan() }
    else { -sign * ((1.0 - fraction) * PI).tan() }
}
fn estimate(x: f32, sqrt: bool) -> f32 {
    // Estimates have architecture-dependent accuracy by contract. Use the
    // corresponding native SSE estimate where supported, otherwise a precise
    // portable result. No managed layout or address is passed to the host.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use std::arch::x86_64::{_mm_cvtss_f32, _mm_rcp_ss, _mm_rsqrt_ss, _mm_set_ss};
        return _mm_cvtss_f32(if sqrt { _mm_rsqrt_ss(_mm_set_ss(x)) } else { _mm_rcp_ss(_mm_set_ss(x)) });
    }
    #[cfg(target_arch = "x86")]
    if std::arch::is_x86_feature_detected!("sse") {
        unsafe {
            use std::arch::x86::{_mm_cvtss_f32, _mm_rcp_ss, _mm_rsqrt_ss, _mm_set_ss};
            return _mm_cvtss_f32(if sqrt { _mm_rsqrt_ss(_mm_set_ss(x)) } else { _mm_rcp_ss(_mm_set_ss(x)) });
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    { if sqrt { 1.0 / x.sqrt() } else { 1.0 / x } }
}
pub(super) fn unary(name: &str, x: f32) -> Option<f32> {
    Some(match name {
        "Acos" => x.acos(), "AcosPi" => x.acos() / PI, "Acosh" => x.acosh(),
        "Asin" => x.asin(), "AsinPi" => x.asin() / PI, "Asinh" => x.asinh(),
        "Atan" => x.atan(), "AtanPi" => x.atan() / PI, "Atanh" => x.atanh(),
        "Cbrt" => x.cbrt(), "Cos" => x.cos(), "CosPi" => cos_pi(x), "Cosh" => x.cosh(),
        "Sin" => x.sin(), "SinPi" => sin_pi(x), "Sinh" => x.sinh(),
        "Tan" => x.tan(), "TanPi" => tan_pi(x), "Tanh" => x.tanh(),
        "DegreesToRadians" => (x * PI) / 180.0,
        "RadiansToDegrees" => (x * 180.0) / PI,
        "Exp" => x.exp(), "ExpM1" => x.exp() - 1.0,
        "Exp2" => 2.0f32.powf(x), "Exp2M1" => 2.0f32.powf(x) - 1.0,
        "Exp10" => 10.0f32.powf(x), "Exp10M1" => 10.0f32.powf(x) - 1.0,
        "Log" => natural_log(x),
        "LogP1" => if x < -1.0 { f32::from_bits(0x7fc0_0000) } else { (x + 1.0).ln() },
        "Log2" => if x < 0.0 { f32::from_bits(0x7fc0_0000) } else { x.log2() },
        "Log2P1" => if x < -1.0 { f32::from_bits(0x7fc0_0000) } else { (x + 1.0).log2() },
        "Log10" => x.log10(), "Log10P1" => (x + 1.0).log10(),
        "ReciprocalEstimate" => estimate(x, false), "ReciprocalSqrtEstimate" => estimate(x, true),
        _ => return None,
    })
}
fn remainder(x: f32, y: f32) -> f32 {
    if x.is_nan() { return x; }
    if y.is_nan() { return y; }
    let ordinary = x % y;
    if ordinary.is_nan() { return NAN; }
    if ordinary == 0.0 && x.is_sign_negative() { return -0.0; }
    let alternate = ordinary - y.abs() * if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 };
    if alternate.abs() == ordinary.abs() {
        let quotient = x / y;
        if quotient.round_ties_even().abs() > quotient.abs() { alternate } else { ordinary }
    } else if alternate.abs() < ordinary.abs() { alternate } else { ordinary }
}
fn root_n(x: f32, n: i32) -> f32 {
    if n == 0 { return NAN; }
    if n == 2 { return if x == 0.0 { 0.0 } else { x.sqrt() }; }
    if n == 3 { return x.cbrt(); }
    if x.is_finite() {
        // Core8 tests finite-input parity after conversion of n to Single.
        let odd = (n as f32).abs() % 2.0 == 1.0;
        if x == 0.0 {
            let magnitude = if n > 0 { 0.0 } else { f32::INFINITY };
            return if odd { magnitude.copysign(x) } else { magnitude };
        }
        if x < 0.0 && !odd { return NAN; }
        return ((f64::from(x.abs())).powf(1.0 / f64::from(n)) as f32).copysign(x);
    }
    if x.is_nan() || x < 0.0 && n & 1 == 0 { return NAN; }
    (if n > 0 { f32::INFINITY } else { 0.0 }).copysign(x)
}
fn binary(name: &str, x: f32, y: f32) -> Option<f32> {
    Some(match name {
        "Atan2" => x.atan2(y), "Atan2Pi" => x.atan2(y) / PI,
        "Pow" => x.powf(y), "Ieee754Remainder" => remainder(x, y),
        "Hypot" => if x.is_infinite() || y.is_infinite() { f32::INFINITY }
            else if x.is_nan() || y.is_nan() { NAN }
            else { ((f64::from(x) * f64::from(x) + f64::from(y) * f64::from(y)).sqrt()) as f32 },
        "Log" => if x.is_nan() { x } else if y.is_nan() { y } else if y == 1.0 || x != 1.0 && (y == 0.0 || y == f32::INFINITY) { NAN } else { natural_log(x) / natural_log(y) },
        _ => return None,
    })
}
fn instance(vm: &mut Runtime, e: &ExternalMethod, args: &[Value], p: &[String]) -> VmResult<Option<Value>> {
    let number = operand(vm, &args[0], Kind::Half)?;
    let bits = number.bits as u16;
    let biased = (bits >> 10) & 31;
    let exponent = (biased as i8) - 15;
    let significand = (bits & 1023) | if biased == 0 { 0 } else { 1024 };
    let name = e.name.as_str();
    if p.is_empty() {
        return Ok(Some(Value::I32(match name {
            "GetExponentByteCount" => 1,
            "GetExponentShortestBitLength" => if exponent < 0 { (9 - (!(exponent as u8)).leading_zeros()) as i32 } else { (8 - (exponent as u8).leading_zeros()) as i32 },
            "GetSignificandByteCount" => 2,
            "GetSignificandBitLength" => 11,
            _ => return Err(unsupported(e)),
        })));
    }
    let trying = name.starts_with("Try");
    let count = if name.contains("Exponent") { 1 } else { 2 };
    let destination = if p[0] == "System.Span`1[System.Byte]" { text::view(vm, &args[1], 5, true)? }
        else if p[0] == "System.Byte[]" { binary_io::buffer(vm, &args[1], args.get(2), true)? }
        else { return Err(unsupported(e)); };
    let output = if trying { Some(output_ref(vm, &args[2], None)?) } else { None };
    if destination.length < count {
        if let Some(output) = output { vm.write_byref(&output, Value::I32(0))?; return Ok(Some(Value::I32(0))); }
        return Err(managed("System.ArgumentException", "destination").into());
    }
    let bytes = if count == 1 { [exponent as u8 as u16, 0] }
        else if name.ends_with("BigEndian") { [significand >> 8, significand & 255] }
        else { [significand & 255, significand >> 8] };
    text::write(vm, &destination, &bytes[..count])?;
    if let Some(output) = output { vm.write_byref(&output, Value::I32(count as i32))?; Ok(Some(Value::I32(1))) }
    else { Ok(Some(Value::I32(count as i32))) }
}
pub(super) fn call(vm: &mut Runtime, e: &ExternalMethod, args: &[Value], kind: Kind, p: &[String], result: &str) -> Option<VmResult<Option<Value>>> {
    if kind != Kind::Half { return None; }
    if e.signature.has_this && (e.name.contains("Exponent") || e.name.contains("Significand")) { return Some(instance(vm, e, args, p)); }
    if e.signature.has_this { return None; }
    let name = e.name.as_str();
    if p == ["System.Half"] && (name == "SinCos" || name == "SinCosPi") {
        return Some((|| {
            let x = operand(vm, &args[0], Kind::Half)?.float();
            let (sin, cos) = if name == "SinCosPi" { (sin_pi(x), cos_pi(x)) } else { (x.sin(), x.cos()) };
            let ty = vm.resolve_sig(e.assembly, &e.signature.return_type, &e.owner.generic_args, &e.method_args)?;
            let left = value(vm, Number { kind, bits: u128::from(half::from_single(sin)) });
            let right = value(vm, Number { kind, bits: u128::from(half::from_single(cos)) });
            Ok(Some(vm.tuple_value(&ty, &[left, right])?))
        })());
    }
    if result != "System.Half" { return None; }
    let selected = if p == ["System.Half"] { unary(name, 1.0).is_some() }
        else if p == ["System.Half", "System.Half"] { binary(name, 1.0, 1.0).is_some() }
        else if p == ["System.Half", "System.Int32"] { name == "RootN" }
        else { p == ["System.Half", "System.Half", "System.Half"] && matches!(name, "FusedMultiplyAdd" | "Lerp") };
    if !selected { return None; }
    Some((|| {
        charge(vm, 8)?;
        let x = operand(vm, &args[0], kind)?.float();
        let number = if p.len() == 1 { unary(name, x).unwrap() }
        else if name == "RootN" { root_n(x, args[1].as_i32()?) }
        else {
            let y = operand(vm, &args[1], kind)?.float();
            if p.len() == 2 { binary(name, x, y).unwrap() }
            else {
                let z = operand(vm, &args[2], kind)?.float();
                if name == "FusedMultiplyAdd" {
                    if y.is_nan() { quiet(y) } else if x.is_nan() { quiet(x) }
                    else if z.is_nan() { quiet(z) }
                    else { let result = x.mul_add(y, z); if result.is_nan() { NAN } else { result } }
                }
                else {
                    let complement = if z.is_nan() { quiet(z) } else { 1.0 - z };
                    add(multiply(x, complement), multiply(y, z))
                }
            }
        };
        Ok(Some(value(vm, Number { kind, bits: u128::from(half::from_single(number)) })))
    })())
}

#[cfg(test)]
mod tests {
use super::*;
#[test]
fn half_advanced_all_encodings_match_independent_coreclr8() {
let data=include_bytes!("../../../validation/dev19/numeric-reference/HalfAdvanced.bin");
let names = ["Acos", "AcosPi", "Acosh", "Asin", "AsinPi", "Asinh", "Atan", "AtanPi", "Atanh", "Cbrt", "Cos", "CosPi", "Cosh", "Sin", "SinPi", "Sinh", "Tan", "TanPi", "Tanh", "DegreesToRadians", "RadiansToDegrees", "Exp", "ExpM1", "Exp2", "Exp2M1", "Exp10", "Exp10M1", "Log", "LogP1", "Log2", "Log2P1", "Log10", "Log10P1", "ReciprocalEstimate", "ReciprocalSqrtEstimate"];
assert_eq!(data.len(),65536*names.len()*2);
let mut failures=Vec::new();
for (column,name) in names.iter().enumerate() {
if !cfg!(target_arch="x86_64") && name.contains("Estimate") { continue; }
let mut count=0; let mut details=Vec::new();
for bits in 0..=65535u16 {
let at=(usize::from(bits)*names.len()+column)*2;let expected=u16::from_le_bytes([data[at],data[at+1]]);
let actual=half::from_single(unary(name,half::to_single(bits)).unwrap());
if actual!=expected {count+=1; if details.len()<12 {details.push(format!("{bits:04x}:{actual:04x}!={expected:04x}"));} }
}
if count!=0 { failures.push(format!("{name}: {count}: {}", details.join(","))); }
}
assert!(failures.is_empty(),"{}",failures.join("\n"));
}
}
