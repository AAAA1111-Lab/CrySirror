//! Managed Complex: two numeric F64 fields, independent of native struct layout.
use super::*;
#[rustfmt::skip]
mod catalog;
mod math;
#[cfg(test)]
mod tests;
mod text;
pub(super) const NAME: &str = "System.Numerics.Complex";
const REAL: u32 = 0xfa64_0000;
const IMAGINARY: u32 = 0xfa64_0001;
const NAN: f64 = f64::from_bits(0xfff8_0000_0000_0000);
#[derive(Clone, Copy, Debug)]
pub(super) struct C {
    pub re: f64,
    pub im: f64,
}
pub(super) fn identity(vm: &Runtime, ty: &TypeHandle) -> Result<bool> {
    Ok(ty.is_builtin() && ty.generic_args.is_empty() && vm.base_type_name(ty)? == NAME)
}
pub(super) fn parents(ty: &TypeHandle) -> Vec<(&'static str, Vec<TypeHandle>)> {
    let mut p = vec![
        ("System.ValueType", vec![]),
        ("System.IFormattable", vec![]),
        ("System.ISpanFormattable", vec![]),
        ("System.IUtf8SpanFormattable", vec![]),
    ];
    for name in [
        "System.IEquatable`1",
        "System.IParsable`1",
        "System.ISpanParsable`1",
        "System.IUtf8SpanParsable`1",
        "System.Numerics.INumberBase`1",
        "System.Numerics.ISignedNumber`1",
        "System.Numerics.IIncrementOperators`1",
        "System.Numerics.IDecrementOperators`1",
    ] {
        p.push((name, vec![ty.clone()]));
    }
    for name in [
        "System.Numerics.IUnaryPlusOperators`2",
        "System.Numerics.IUnaryNegationOperators`2",
        "System.Numerics.IAdditiveIdentity`2",
        "System.Numerics.IMultiplicativeIdentity`2",
    ] {
        p.push((name, vec![ty.clone(), ty.clone()]));
    }
    for name in [
        "System.Numerics.IAdditionOperators`3",
        "System.Numerics.ISubtractionOperators`3",
        "System.Numerics.IMultiplyOperators`3",
        "System.Numerics.IDivisionOperators`3",
    ] {
        p.push((name, vec![ty.clone(), ty.clone(), ty.clone()]));
    }
    p.push((
        "System.Numerics.IEqualityOperators`3",
        vec![ty.clone(), ty.clone(), TypeHandle::builtin(2)],
    ));
    p
}
fn value_for(ty: TypeHandle, n: C) -> Value {
    let mut s = StructValue::new(ty.clone());
    s.fields.insert(field(&ty, REAL), Value::F64(n.re));
    s.fields.insert(field(&ty, IMAGINARY), Value::F64(n.im));
    Value::Struct(Box::new(s))
}
pub(super) fn value(vm: &mut Runtime, n: C) -> Value {
    value_for(vm.builtin_type(NAME), n)
}
pub(super) fn read(vm: &Runtime, input: &Value) -> Result<Option<C>> {
    let input = vm.deref(input)?;
    let record = match input {
        Value::Struct(s) => s,
        Value::Object(o) => match vm.heap.get(o)? {
            ObjectData::Boxed { ty, value }
                if ty.is_builtin() && vm.base_type_name(ty)? == NAME =>
            {
                let Value::Struct(s) = value else {
                    return Err(invalid("Complex box payload"));
                };
                if s.ty != *ty {
                    return Err(invalid("Complex box identity"));
                }
                s.clone()
            }
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    if !record.ty.is_builtin() || vm.base_type_name(&record.ty)? != NAME {
        return Ok(None);
    }
    if !identity(vm, &record.ty)? || record.fields.len() != 2 {
        return Err(invalid("Complex storage shape"));
    }
    let Some(Value::F64(re)) = record.fields.get(&field(&record.ty, REAL)) else {
        return Err(invalid("Complex real field"));
    };
    let Some(Value::F64(im)) = record.fields.get(&field(&record.ty, IMAGINARY)) else {
        return Err(invalid("Complex imaginary field"));
    };
    Ok(Some(C::new(*re, *im)))
}
fn operand(vm: &Runtime, input: &Value) -> Result<C> {
    read(vm, input)?.ok_or_else(|| invalid("Complex operand identity"))
}
fn scalar(vm: &Runtime, input: &Value) -> Result<f64> {
    match vm.deref(input)? {
        Value::F64(n) => Ok(n),
        _ => Err(invalid("Complex scalar operand requires Double")),
    }
}
pub(super) fn hash(vm: &Runtime, input: &Value) -> Result<Option<i32>> {
    Ok(read(vm, input)?.map(|n| {
        let mut h = 2166136261u32;
        for f in [n.re, n.im] {
            let bits = if f == 0.0 {
                0
            } else if f.is_nan() {
                0x7ff0_0000_0000_0000
            } else {
                f.to_bits()
            };
            for b in bits.to_le_bytes() {
                h = (h ^ u32::from(b)).wrapping_mul(16777619);
            }
        }
        h as i32
    }))
}
pub(super) fn equal(vm: &Runtime, a: &Value, b: &Value) -> Result<Option<bool>> {
    Ok(match (read(vm, a)?, read(vm, b)?) {
        (None, None) => None,
        (Some(a), Some(b)) => Some(a.equals(b)),
        _ => Some(false),
    })
}
pub(super) fn display(vm: &mut Runtime, input: &Value) -> Result<Option<String>> {
    let Some(n) = read(vm, input)? else {
        return Ok(None);
    };
    text::format(vm, n, "").map(Some)
}
fn output(vm: &mut Runtime, input: &Value) -> Result<ManagedByRef> {
    let ty = vm.builtin_type(NAME);
    conversions::output(vm, input, &ty)
}
pub(super) fn schema(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
) -> Result<Option<(Vec<String>, String)>> {
    let Some((p, r)) = shape(vm, e, args)? else {
        return Ok(None);
    };
    let lookup = if matches!(owner, "System.Object" | "System.ValueType") {
        if !e.owner.generic_args.is_empty()
            || !e.signature.has_this
            || !((matches!(e.name.as_str(), "ToString" | "GetHashCode") && p.is_empty())
                || (e.name == "Equals" && p == ["System.Object"]))
        {
            return Ok(None);
        }
        NAME.to_owned()
    } else {
        vm.type_name(&e.owner)?
    };
    if owner == NAME && !e.owner.generic_args.is_empty() {
        return Ok(None);
    }
    let names = e
        .method_args
        .iter()
        .map(|t| vm.type_name(t))
        .collect::<Result<Vec<_>>>()?;
    let bind = |s: &str| {
        let mut s = s.to_owned();
        for (i, n) in names.iter().enumerate() {
            s = s.replace(&format!("@{i}"), n);
        }
        s
    };
    let key = (lookup.as_str(), e.name.as_str());
    let start = catalog::API.partition_point(|row| (row.0, row.1) < key);
    let valid = catalog::API[start..]
        .iter()
        .take_while(|row| (row.0, row.1) == key)
        .any(|row| {
            row.2 == e.signature.has_this
                && row.3 == e.method_args.len()
                && bind(row.4) == r
                && row.5.len() == p.len()
                && row.5.iter().zip(&p).all(|(a, b)| bind(a) == *b)
        });
    Ok(valid.then_some((p, r)))
}
pub(super) fn static_target(
    vm: &mut Runtime,
    target: &CallTarget,
    ty: &TypeHandle,
) -> Result<Option<CallTarget>> {
    let CallTarget::External(e) = target else {
        return Ok(None);
    };
    if !identity(vm, ty)? || !e.owner.is_builtin() || e.signature.has_this {
        return Ok(None);
    }
    let owner = vm.base_type_name(&e.owner)?;
    if !parents(ty)
        .iter()
        .any(|(n, a)| *n == owner && *a == e.owner.generic_args)
    {
        return Ok(None);
    }
    let args = vec![Value::Null; e.signature.params.len()];
    Ok(schema(vm, e, &args, &owner)?
        .is_some()
        .then_some(target.clone()))
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
) -> Option<VmResult<Option<Value>>> {
    let direct = owner == NAME;
    let possible = direct
        || e.owner
            .generic_args
            .first()
            .is_some_and(|t| identity(vm, t).unwrap_or(false))
        || e.signature.has_this
            && matches!(
                owner,
                "System.Object"
                    | "System.ValueType"
                    | "System.IFormattable"
                    | "System.ISpanFormattable"
                    | "System.IUtf8SpanFormattable"
            )
            && args
                .first()
                .is_some_and(|v| read(vm, v).map_or(true, |n| n.is_some()));
    if !possible {
        return None;
    }
    Some((|| {
        let Some((p, r)) = schema(vm, e, args, owner)? else {
            return Err(unsupported(e));
        };
        charge(vm, 8)?;
        let name = e.name.rsplit('.').next().unwrap_or(&e.name);
        if let Some(result) = text::call(vm, e, args, &p, name) {
            return result;
        }
        if name == ".ctor" || e.name == ".ctor" {
            let address = match &args[0] {
                Value::ByRef(_) => Some(output(vm, &args[0])?),
                Value::Object(o) => {
                    operand(vm, &args[0])?;
                    match vm.heap.get(*o)? {
                        ObjectData::Boxed { ty, .. } if identity(vm, ty)? => {}
                        _ => return Err(invalid("Complex constructor receiver").into()),
                    }
                    None
                }
                _ => return Err(invalid("Complex constructor receiver").into()),
            };
            let n = C::new(scalar(vm, &args[1])?, scalar(vm, &args[2])?);
            let value = value(vm, n);
            if let Some(address) = address {
                vm.write_byref(&address, value)?;
            } else {
                let ObjectData::Boxed { value: stored, .. } =
                    vm.heap.get_mut(args[0].as_object()?)?
                else {
                    unreachable!()
                };
                *stored = value;
            }
            return Ok(None);
        }
        if e.signature.has_this {
            let n = operand(vm, &args[0])?;
            return Ok(Some(match name {
                "get_Real" => Value::F64(n.re),
                "get_Imaginary" => Value::F64(n.im),
                "get_Magnitude" => Value::F64(n.abs()),
                "get_Phase" => Value::F64(n.phase()),
                "GetHashCode" => Value::I32(hash(vm, &args[0])?.unwrap()),
                "Equals" => Value::I32(i32::from(if p == ["System.Object"] {
                    read(vm, &args[1])?.is_some_and(|b| n.equals(b))
                } else {
                    n.equals(operand(vm, &args[1])?)
                })),
                _ => return Err(unsupported(e)),
            }));
        }
        if matches!(name, "op_Implicit" | "op_Explicit") {
            let n = conversion(vm, &args[0], &p[0], NAME, Mode::Checked)?
                .ok_or_else(|| unsupported(e))?;
            return Ok(Some(n));
        }
        let result = match name {
            "get_Zero" | "get_AdditiveIdentity" => C::ZERO,
            "get_One" | "get_MultiplicativeIdentity" => C::ONE,
            "get_NegativeOne" => C::new(-1.0, 0.0),
            "get_Radix" => return Ok(Some(Value::I32(2))),
            "FromPolarCoordinates" => {
                let m = scalar(vm, &args[0])?;
                let p = scalar(vm, &args[1])?;
                C::new(m * p.cos(), m * p.sin())
            }
            "op_Equality" | "op_Inequality" => {
                return Ok(Some(Value::I32(i32::from(
                    operand(vm, &args[0])?.eq(operand(vm, &args[1])?) == (name == "op_Equality"),
                ))))
            }
            name if name.starts_with("Is") => {
                return Ok(Some(Value::I32(i32::from(
                    operand(vm, &args[0])?.predicate(name),
                ))))
            }
            "MaxMagnitude" | "MinMagnitude" | "MaxMagnitudeNumber" | "MinMagnitudeNumber" => {
                operand(vm, &args[0])?.magnitude(
                    operand(vm, &args[1])?,
                    name.starts_with("Min"),
                    name.ends_with("Number"),
                )
            }
            "Add"
            | "op_Addition"
            | "op_CheckedAddition"
            | "Subtract"
            | "op_Subtraction"
            | "op_CheckedSubtraction"
            | "Multiply"
            | "op_Multiply"
            | "op_CheckedMultiply"
            | "Divide"
            | "op_Division"
            | "op_CheckedDivision" => {
                let left_real = p[0] == "System.Double";
                let right_real = p[1] == "System.Double";
                let a = if left_real {
                    C::new(scalar(vm, &args[0])?, 0.0)
                } else {
                    operand(vm, &args[0])?
                };
                let b = if right_real {
                    C::new(scalar(vm, &args[1])?, 0.0)
                } else {
                    operand(vm, &args[1])?
                };
                if name.contains("Add") {
                    if right_real {
                        C::new(math::add(a.re, b.re), a.im)
                    } else if left_real {
                        C::new(math::add(a.re, b.re), b.im)
                    } else {
                        a.add(b)
                    }
                } else if name.contains("Sub") {
                    if right_real {
                        C::new(math::sub(a.re, b.re), a.im)
                    } else if left_real {
                        C::new(math::sub(a.re, b.re), -b.im)
                    } else {
                        a.sub(b)
                    }
                } else if name.contains("Mul") {
                    if right_real {
                        a.mul_real(b.re, false)
                    } else if left_real {
                        b.mul_real(a.re, true)
                    } else {
                        a.mul(b)
                    }
                } else if right_real {
                    a.div_real(b.re)
                } else if left_real {
                    C::real_div(a.re, b)
                } else {
                    a.div(b)
                }
            }
            _ => {
                let a = operand(vm, &args[0])?;
                match name {
                    "Abs" => {
                        if r == "System.Double" {
                            return Ok(Some(Value::F64(a.abs())));
                        }
                        C::new(a.abs(), 0.0)
                    }
                    "Negate" | "op_UnaryNegation" | "op_CheckedUnaryNegation" => a.neg(),
                    "op_UnaryPlus" => a,
                    "op_Increment" | "op_CheckedIncrement" => a.add(C::ONE),
                    "op_Decrement" | "op_CheckedDecrement" => a.sub(C::ONE),
                    "Conjugate" => C::new(a.re, -a.im),
                    "Reciprocal" => {
                        if a.eq(C::ZERO) {
                            C::ZERO
                        } else {
                            C::ONE.div(a)
                        }
                    }
                    "Sin" => a.sin(),
                    "Cos" => a.cos(),
                    "Tan" => a.tan(),
                    "Sinh" => {
                        let n = C::new(-a.im, a.re).sin();
                        C::new(n.im, -n.re)
                    }
                    "Cosh" => C::new(-a.im, a.re).cos(),
                    "Tanh" => {
                        let n = C::new(-a.im, a.re).tan();
                        C::new(n.im, -n.re)
                    }
                    "Asin" => a.asin(false),
                    "Acos" => a.asin(true),
                    "Atan" => C::I.div(C::new(2.0, 0.0)).mul(
                        C::ONE
                            .sub(C::I.mul(a))
                            .log()
                            .sub(C::ONE.add(C::I.mul(a)).log()),
                    ),
                    "Log" => {
                        if p.len() == 1 {
                            a.log()
                        } else {
                            a.log().div(C::new(scalar(vm, &args[1])?, 0.0).log())
                        }
                    }
                    "Log10" => {
                        let n = a.log();
                        C::new(0.43429448190325 * n.re, 0.43429448190325 * n.im)
                    }
                    "Exp" => {
                        let er = a.re.exp();
                        C::new(er * a.im.cos(), er * a.im.sin())
                    }
                    "Sqrt" => a.sqrt(),
                    "Pow" => a.pow(if p[1] == "System.Double" {
                        C::new(scalar(vm, &args[1])?, 0.0)
                    } else {
                        operand(vm, &args[1])?
                    }),
                    _ => return Err(unsupported(e)),
                }
            }
        };
        Ok(Some(value(vm, result)))
    })())
}
pub(super) fn conversion(
    vm: &mut Runtime,
    input: &Value,
    source: &str,
    target: &str,
    mode: Mode,
) -> Result<Option<Value>> {
    if target == NAME {
        if source == NAME {
            return Ok(Some(value(vm, operand(vm, input)?)));
        }
        let real = if source == "System.Numerics.BigInteger" {
            let n = big_integer::numeric_conversion(vm, input, source, "System.Double", mode)?
                .ok_or_else(|| invalid("BigInteger to Complex"))?;
            scalar(vm, &n)?
        } else {
            match operations::source(vm, input, source)? {
                Source::Signed(n) => n as f64,
                Source::Unsigned(n) => n as f64,
                Source::Float(n) => n,
            }
        };
        return Ok(Some(value(vm, C::new(real, 0.0))));
    }
    if source != NAME {
        return Ok(None);
    }
    let n = operand(vm, input)?;
    let float_target = matches!(target, "System.Half" | "System.Single" | "System.Double");
    let real = if mode == Mode::Checked && n.im != 0.0 {
        if !float_target {
            return Err(overflow());
        }
        NAN
    } else {
        n.re
    };
    if target == "System.Decimal" && real.is_nan() {
        return Err(overflow());
    }
    conversions::convert(
        vm,
        &Value::F64(real),
        "System.Double",
        target,
        if target == "System.Numerics.BigInteger" {
            Mode::Checked
        } else if float_target {
            Mode::Truncating
        } else {
            mode
        },
    )
    .map(Some)
}
impl Runtime {
    pub(crate) fn numeric_complex_field(
        &mut self,
        owner: &TypeHandle,
        name: &str,
        assembly: usize,
        signature: &TypeSig,
        method_args: &[TypeHandle],
    ) -> Result<Option<FieldHandle>> {
        if !identity(self, owner)? {
            return Ok(None);
        }
        if !catalog::FIELDS
            .iter()
            .any(|row| row.0 == NAME && row.1 == name && !row.2 && row.3 == NAME)
        {
            return Ok(None);
        }
        let (index, n) = match name {
            "Zero" => (0, C::ZERO),
            "One" => (1, C::ONE),
            "ImaginaryOne" => (2, C::I),
            "NaN" => (3, C::NAN),
            "Infinity" => (4, C::new(f64::INFINITY, f64::INFINITY)),
            _ => return Ok(None),
        };
        if !matches!(signature, TypeSig::ValueType(_))
            || self.resolve_sig(assembly, signature, &[], method_args)? != *owner
        {
            return Err(Error::MissingField(format!(
                "Complex::{name} has an incompatible signature"
            )));
        }
        let key = field(owner, 0xfa64_0100 + index);
        self.statics
            .entry(key.clone())
            .or_insert_with(|| value_for(owner.clone(), n));
        Ok(Some(key))
    }
}
