use super::*;

pub(super) fn normalize(mut a: [f32; 16]) -> [f32; 16] {
    let square = fixed::dot(&a[..3], &a[..3]);
    if (square - 1.0).abs() < f32::EPSILON {
        return a;
    }
    let inverse = 1.0 / square.sqrt();
    for item in &mut a[..4] {
        *item *= inverse;
    }
    a
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    _result: &str,
) -> VmResult<Option<Value>> {
    let name = e.name.as_str();
    if name == "CreateFromVertices" {
        let a = fixed_operand(vm, &args[0], Fixed::V3)?;
        let b = fixed_operand(vm, &args[1], Fixed::V3)?;
        let c = fixed_operand(vm, &args[2], Fixed::V3)?;
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        // The software path multiplies by the reciprocal, including zero normals.
        let cross = fixed::cross(&ab, &ac);
        let inverse = 1.0 / fixed::dot(&cross, &cross).sqrt();
        let mut result = [0.0; 16];
        for i in 0..3 {
            result[i] = cross[i] * inverse;
        }
        result[3] = -fixed::dot(&result[..3], &a[..3]);
        return Ok(Some(fixed_value(vm, Fixed::Plane, &result)));
    }
    let a = fixed_operand(vm, &args[0], Fixed::Plane)?;
    if matches!(name, "Dot" | "DotCoordinate" | "DotNormal") {
        let kind = if name == "Dot" { Fixed::V4 } else { Fixed::V3 };
        let b = fixed_operand(vm, &args[1], kind)?;
        let result = if name == "Dot" {
            fixed::dot(&a[..4], &b[..4])
        } else {
            let n = fixed::dot(&a[..3], &b[..3]);
            if name == "DotCoordinate" {
                n + a[3]
            } else {
                n
            }
        };
        return Ok(Some(Value::F32(result)));
    }
    let mut result = [0.0; 16];
    match name {
        "Normalize" => result = normalize(a),
        "Transform" if p[1] == Fixed::M44.name() => {
            let m = fixed_operand(vm, &args[1], Fixed::M44)?;
            let (_, inverse) = matrix::invert(&m, Fixed::M44);
            for i in 0..4 {
                result[i] = fixed::dot(&a[..4], &inverse[i * 4..i * 4 + 4]);
            }
        }
        "Transform" => {
            let source = fixed_value(vm, Fixed::V3, &a);
            result = fixed::transform(
                vm,
                &source,
                Fixed::V3,
                &args[1],
                Fixed::Q.name(),
                Fixed::V3,
                true,
            )?;
            result[3] = a[3];
        }
        _ => return Err(unsupported(e)),
    }
    Ok(Some(fixed_value(vm, Fixed::Plane, &result)))
}
