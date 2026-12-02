use super::*;

pub(super) fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sum = a[0] * b[0];
    for i in 1..a.len() {
        sum += a[i] * b[i];
    }
    sum
}
pub(super) fn cross(a: &[f32], b: &[f32]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(super) fn normalize3(a: &[f32]) -> [f32; 3] {
    let length = dot(&a[..3], &a[..3]).sqrt();
    [a[0] / length, a[1] / length, a[2] / length]
}
pub(super) fn identity(kind: Fixed) -> [f32; 16] {
    let mut a = [0.0; 16];
    match kind {
        Fixed::Q => a[3] = 1.0,
        Fixed::M32 => {
            a[0] = 1.0;
            a[3] = 1.0;
        }
        Fixed::M44 => {
            for i in 0..4 {
                a[i * 5] = 1.0;
            }
        }
        _ => {}
    }
    a
}
fn index(value: &Value, count: usize) -> Result<usize> {
    let i = value.as_i32()?;
    if i < 0 || i as usize >= count {
        return Err(managed("System.ArgumentOutOfRangeException", "index"));
    }
    Ok(i as usize)
}
fn construct(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    kind: Fixed,
    p: &[String],
) -> VmResult<Option<Value>> {
    let mut result = [0.0; 16];
    let values = &args[1..];
    if p.first()
        .is_some_and(|n| n == "System.ReadOnlySpan`1[System.Single]")
    {
        let view = packed::slice(vm, &values[0], &TypeHandle::builtin(12), None, false)?;
        for (i, n) in packed::read_slice(vm, &view, kind.count())?
            .iter()
            .enumerate()
        {
            result[i] = scalar(n)?;
        }
    } else if kind == Fixed::M44 && p == ["System.Numerics.Matrix3x2"] {
        let a = fixed_operand(vm, &values[0], Fixed::M32)?;
        result = identity(kind);
        result[0] = a[0];
        result[1] = a[1];
        result[4] = a[2];
        result[5] = a[3];
        result[12] = a[4];
        result[13] = a[5];
    } else if p == ["System.Single"] {
        result[..kind.count()].fill(scalar(&values[0])?);
    } else {
        let mut index = 0;
        for (value, parameter) in values.iter().zip(p) {
            if let Some(source) = Fixed::from_name(parameter) {
                let data = fixed_operand(vm, value, source)?;
                if index + source.count() > kind.count() {
                    return Err(invalid("vector constructor components").into());
                }
                result[index..index + source.count()].copy_from_slice(&data[..source.count()]);
                index += source.count();
            } else {
                if index >= kind.count() {
                    return Err(invalid("vector constructor components").into());
                }
                result[index] = scalar(value)?;
                index += 1;
            }
        }
        if index != kind.count() {
            return Err(invalid("vector constructor component count").into());
        }
    }
    let ty = vm.builtin_type(kind.name());
    let result = fixed_value(vm, kind, &result);
    write_receiver(vm, &args[0], result, &ty)?;
    let _ = e;
    Ok(None)
}
pub(super) fn transform(
    vm: &Runtime,
    input: &Value,
    source: Fixed,
    transform: &Value,
    transform_name: &str,
    target: Fixed,
    normal: bool,
) -> Result<[f32; 16]> {
    let a = fixed_operand(vm, input, source)?;
    let mut result = [0.0; 16];
    let source_count = source.count();
    let xyz = source_count.min(3);
    if transform_name == Fixed::Q.name() {
        let q = fixed_operand(vm, transform, Fixed::Q)?;
        let x2 = q[0] + q[0];
        let y2 = q[1] + q[1];
        let z2 = q[2] + q[2];
        let wx2 = q[3] * x2;
        let wy2 = q[3] * y2;
        let wz2 = q[3] * z2;
        let xx2 = q[0] * x2;
        let xy2 = q[0] * y2;
        let xz2 = q[0] * z2;
        let yy2 = q[1] * y2;
        let yz2 = q[1] * z2;
        let zz2 = q[2] * z2;
        let m = [
            [1.0 - yy2 - zz2, xy2 - wz2, xz2 + wy2],
            [xy2 + wz2, 1.0 - xx2 - zz2, yz2 - wx2],
            [xz2 - wy2, yz2 + wx2, 1.0 - xx2 - yy2],
        ];
        for i in 0..target.count().min(3) {
            result[i] = dot(&a[..xyz], &m[i][..xyz]);
        }
        if target == Fixed::V4 {
            result[3] = if source == Fixed::V4 { a[3] } else { 1.0 };
        }
    } else {
        let kind =
            Fixed::from_name(transform_name).ok_or_else(|| invalid("vector transform type"))?;
        let m = fixed_operand(vm, transform, kind)?;
        let columns = if kind == Fixed::M32 { 2 } else { 4 };
        let translation = if kind == Fixed::M32 { 4 } else { 12 };
        for i in 0..target.count() {
            let mut sum = a[0] * m[i];
            for j in 1..source_count.min(if normal { 3 } else { 4 }) {
                sum += a[j] * m[j * columns + i];
            }
            if !normal && source != Fixed::V4 {
                sum += m[translation + i];
            }
            result[i] = sum;
        }
    }
    Ok(result)
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    kind: Fixed,
    p: &[String],
    result: &str,
) -> VmResult<Option<Value>> {
    let name = e.name.as_str();
    let count = kind.count();
    charge(vm, count * 2)?;
    for (index, parameter) in p.iter().enumerate() {
        if let Some(parameter_kind) = Fixed::from_name(parameter) {
            fixed_operand(
                vm,
                &args[index + usize::from(e.signature.has_this)],
                parameter_kind,
            )?;
        }
    }
    if name == ".ctor" {
        return construct(vm, e, args, kind, p);
    }
    if !e.signature.has_this && name.starts_with("get_") {
        let mut data = if name == "get_Identity" {
            identity(kind)
        } else {
            [0.0; 16]
        };
        match name {
            "get_Zero" | "get_Identity" => {}
            "get_One" => data[..count].fill(1.0),
            "get_UnitX" => data[0] = 1.0,
            "get_UnitY" => data[1] = 1.0,
            "get_UnitZ" => data[2] = 1.0,
            "get_UnitW" => data[3] = 1.0,
            _ => return Err(unsupported(e)),
        }
        return Ok(Some(fixed_value(vm, kind, &data)));
    }
    if e.signature.has_this {
        let a = fixed_operand(vm, &args[0], kind)?;
        match name {
            "Equals" => {
                return Ok(Some(Value::I32(i32::from(
                    equal(vm, &args[0], &args[1])?.unwrap_or(false),
                ))))
            }
            "GetHashCode" => return Ok(Some(Value::I32(hash(vm, &args[0])?.unwrap()))),
            "ToString" => {
                let format = text::arguments(vm, args, p, 1)?;
                let record = read(vm, &args[0])?.unwrap();
                let text = text::record(vm, &record, &format)?;
                return Ok(Some(Value::Object(vm.string(&text)?)));
            }
            "get_IsIdentity" => {
                return Ok(Some(Value::I32(i32::from(
                    a[..count] == identity(kind)[..count],
                ))))
            }
            "Length" | "LengthSquared" => {
                let square = dot(&a[..count], &a[..count]);
                return Ok(Some(Value::F32(if name == "Length" {
                    square.sqrt()
                } else {
                    square
                })));
            }
            "get_Item" | "set_Item" => {
                let i = if matches!(kind, Fixed::M32 | Fixed::M44) {
                    let columns = if kind == Fixed::M32 { 2 } else { 4 };
                    index(&args[1], count / columns)? * columns + index(&args[2], columns)?
                } else {
                    index(&args[1], count)?
                };
                if name == "get_Item" {
                    return Ok(Some(Value::F32(a[i])));
                }
                let mut a = a;
                a[i] = scalar(args.last().unwrap())?;
                let ty = vm.builtin_type(kind.name());
                let value = fixed_value(vm, kind, &a);
                write_receiver(vm, &args[0], value, &ty)?;
                return Ok(None);
            }
            "get_Translation" => {
                let (start, kind) = if kind == Fixed::M32 {
                    (4, Fixed::V2)
                } else {
                    (12, Fixed::V3)
                };
                return Ok(Some(fixed_value(vm, kind, &a[start..])));
            }
            "set_Translation" => {
                let (start, source) = if kind == Fixed::M32 {
                    (4, Fixed::V2)
                } else {
                    (12, Fixed::V3)
                };
                let source_value = fixed_operand(vm, &args[1], source)?;
                let mut a = a;
                a[start..start + source.count()].copy_from_slice(&source_value[..source.count()]);
                let ty = vm.builtin_type(kind.name());
                let value = fixed_value(vm, kind, &a);
                write_receiver(vm, &args[0], value, &ty)?;
                return Ok(None);
            }
            "CopyTo" | "TryCopyTo" => {
                let view =
                    packed::slice(vm, &args[1], &TypeHandle::builtin(12), args.get(2), true)?;
                if name == "TryCopyTo" && view.length < count {
                    return Ok(Some(Value::I32(0)));
                }
                packed::write_slice(
                    vm,
                    &view,
                    a[..count].iter().copied().map(Value::F32).collect(),
                )?;
                return Ok((name == "TryCopyTo").then_some(Value::I32(1)));
            }
            _ => {}
        }
    }
    if matches!(name, "op_Equality" | "op_Inequality") {
        let a = fixed_operand(vm, &args[0], kind)?;
        let b = fixed_operand(vm, &args[1], kind)?;
        let equal = a[..count].iter().zip(b).all(|(&a, b)| a == b);
        return Ok(Some(Value::I32(i32::from(if name == "op_Equality" {
            equal
        } else {
            !equal
        }))));
    }
    if matches!(kind, Fixed::M32 | Fixed::M44) {
        return matrix::call(vm, e, args, kind, p, result);
    }
    if kind == Fixed::Q {
        return quaternion::call(vm, e, args, p, result);
    }
    if kind == Fixed::Plane {
        return plane::call(vm, e, args, p, result);
    }
    if matches!(name, "Transform" | "TransformNormal") {
        let source = Fixed::from_name(&p[0]).ok_or_else(|| invalid("vector transform source"))?;
        let value = transform(
            vm,
            &args[0],
            source,
            &args[1],
            &p[1],
            kind,
            name == "TransformNormal",
        )?;
        return Ok(Some(fixed_value(vm, kind, &value)));
    }
    let operation = match name {
        "op_Addition" => "Add",
        "op_Subtraction" => "Subtract",
        "op_Multiply" => "Multiply",
        "op_Division" => "Divide",
        "op_UnaryNegation" => "Negate",
        name => name,
    };
    let a = if p[0] == "System.Single" {
        [scalar(&args[0])?; 16]
    } else {
        fixed_operand(vm, &args[0], kind)?
    };
    let mut values = [0.0; 16];
    if p.len() == 1 {
        let length = if operation == "Normalize" {
            dot(&a[..count], &a[..count]).sqrt()
        } else {
            1.0
        };
        for i in 0..count {
            values[i] = match operation {
                "Abs" => a[i].abs(),
                "Negate" => 0.0 - a[i],
                "SquareRoot" => a[i].sqrt(),
                "Normalize" => a[i] / length,
                _ => return Err(unsupported(e)),
            };
        }
    } else {
        let b = if p[1] == "System.Single" {
            [scalar(&args[1])?; 16]
        } else {
            fixed_operand(vm, &args[1], kind)?
        };
        if operation == "Dot" {
            return Ok(Some(Value::F32(dot(&a[..count], &b[..count]))));
        }
        if matches!(operation, "Distance" | "DistanceSquared") {
            let mut delta = [0.0; 16];
            for i in 0..count {
                delta[i] = a[i] - b[i];
            }
            let square = dot(&delta[..count], &delta[..count]);
            return Ok(Some(Value::F32(if operation == "Distance" {
                square.sqrt()
            } else {
                square
            })));
        }
        if operation == "Cross" {
            values[..3].copy_from_slice(&cross(&a, &b));
        } else if operation == "Reflect" {
            let scale = 2.0 * dot(&a[..count], &b[..count]);
            for i in 0..count {
                values[i] = a[i] - scale * b[i];
            }
        } else if operation == "Lerp" {
            let t = scalar(&args[2])?;
            for i in 0..count {
                values[i] = a[i] * (1.0 - t) + b[i] * t;
            }
        } else if operation == "Clamp" {
            let c = fixed_operand(vm, &args[2], kind)?;
            for i in 0..count {
                let low = if a[i] > b[i] { a[i] } else { b[i] };
                values[i] = if low < c[i] { low } else { c[i] };
            }
        } else {
            for i in 0..count {
                values[i] = match operation {
                    "Add" => a[i] + b[i],
                    "Subtract" => a[i] - b[i],
                    "Multiply" => a[i] * b[i],
                    "Divide" => a[i] / b[i],
                    "Min" => {
                        if a[i] < b[i] {
                            a[i]
                        } else {
                            b[i]
                        }
                    }
                    "Max" => {
                        if a[i] > b[i] {
                            a[i]
                        } else {
                            b[i]
                        }
                    }
                    _ => return Err(unsupported(e)),
                };
            }
        }
    }
    Ok(Some(fixed_value(vm, kind, &values)))
}
