//! Scalar matrix algorithms with Single rounding at every managed operation.
use super::*;

fn minors(a: &[f32; 16], row: usize, other: usize) -> [f32; 6] {
    let (i, j) = (row * 4, other * 4);
    [
        a[i + 2] * a[j + 3] - a[i + 3] * a[j + 2],
        a[i + 1] * a[j + 3] - a[i + 3] * a[j + 1],
        a[i + 1] * a[j + 2] - a[i + 2] * a[j + 1],
        a[i] * a[j + 3] - a[i + 3] * a[j],
        a[i] * a[j + 2] - a[i + 2] * a[j],
        a[i] * a[j + 1] - a[i + 1] * a[j],
    ]
}
fn cofactors(a: &[f32; 16], row: usize, m: &[f32; 6]) -> [f32; 4] {
    let i = row * 4;
    [
        (a[i + 1] * m[0] - a[i + 2] * m[1]) + a[i + 3] * m[2],
        -((a[i] * m[0] - a[i + 2] * m[3]) + a[i + 3] * m[4]),
        (a[i] * m[1] - a[i + 1] * m[3]) + a[i + 3] * m[5],
        -((a[i] * m[2] - a[i + 1] * m[4]) + a[i + 2] * m[5]),
    ]
}
fn determinant(a: &[f32; 16], kind: Fixed) -> f32 {
    if kind == Fixed::M32 {
        return a[0] * a[3] - a[2] * a[1];
    }
    let m = minors(a, 2, 3);
    // GetDeterminant's subtractions are distinct from Invert's signed cofactors.
    ((a[0] * ((a[5] * m[0] - a[6] * m[1]) + a[7] * m[2])
        - a[1] * ((a[4] * m[0] - a[6] * m[3]) + a[7] * m[4]))
        + a[2] * ((a[4] * m[1] - a[5] * m[3]) + a[7] * m[5]))
        - a[3] * ((a[4] * m[2] - a[5] * m[4]) + a[6] * m[5])
}
pub(super) fn invert(a: &[f32; 16], kind: Fixed) -> (bool, [f32; 16]) {
    let mut r = [0.0; 16];
    if kind == Fixed::M32 {
        let det = determinant(a, kind);
        if det.abs() < f32::from_bits(1) {
            r[..6].fill(NEG_NAN);
            return (false, r);
        }
        let inv = 1.0 / det;
        r[..6].copy_from_slice(&[
            a[3] * inv,
            -a[1] * inv,
            -a[2] * inv,
            a[0] * inv,
            (a[2] * a[5] - a[4] * a[3]) * inv,
            (a[4] * a[1] - a[0] * a[5]) * inv,
        ]);
        return (true, r);
    }
    let m = minors(a, 2, 3);
    let c = cofactors(a, 1, &m);
    let det = ((a[0] * c[0] + a[1] * c[1]) + a[2] * c[2]) + a[3] * c[3];
    if det.abs() < f32::from_bits(1) {
        r.fill(NEG_NAN);
        return (false, r);
    }
    let inv = 1.0 / det;
    for i in 0..4 {
        r[i * 4] = c[i] * inv;
    }
    let c = cofactors(a, 0, &m);
    for i in 0..4 {
        r[i * 4 + 1] = -c[i] * inv;
    }
    let c = cofactors(a, 0, &minors(a, 1, 3));
    for i in 0..4 {
        r[i * 4 + 2] = c[i] * inv;
    }
    let c = cofactors(a, 0, &minors(a, 1, 2));
    for i in 0..4 {
        r[i * 4 + 3] = -c[i] * inv;
    }
    (true, r)
}
fn multiply(a: &[f32; 16], b: &[f32; 16], kind: Fixed) -> [f32; 16] {
    let mut r = [0.0; 16];
    if kind == Fixed::M32 {
        for row in 0..3 {
            for col in 0..2 {
                r[row * 2 + col] = a[row * 2] * b[col] + a[row * 2 + 1] * b[2 + col];
            }
        }
        r[4] += b[4];
        r[5] += b[5];
    } else {
        for row in 0..4 {
            for col in 0..4 {
                let i = row * 4;
                r[i + col] = ((a[i] * b[col] + a[i + 1] * b[4 + col]) + a[i + 2] * b[8 + col])
                    + a[i + 3] * b[12 + col];
            }
        }
    }
    r
}
pub(super) fn from_quaternion(q: &[f32; 16]) -> [f32; 16] {
    let (xx, yy, zz) = (q[0] * q[0], q[1] * q[1], q[2] * q[2]);
    let (xy, zw, zx, yw, yz, xw) = (
        q[0] * q[1],
        q[2] * q[3],
        q[2] * q[0],
        q[1] * q[3],
        q[1] * q[2],
        q[0] * q[3],
    );
    [
        1.0 - 2.0 * (yy + zz),
        2.0 * (xy + zw),
        2.0 * (zx - yw),
        0.0,
        2.0 * (xy - zw),
        1.0 - 2.0 * (zz + xx),
        2.0 * (yz + xw),
        0.0,
        2.0 * (zx + yw),
        2.0 * (yz - xw),
        1.0 - 2.0 * (yy + xx),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}
fn descending(v: [f32; 3]) -> [usize; 3] {
    if v[0] < v[1] {
        if v[1] < v[2] {
            [2, 1, 0]
        } else if v[0] < v[2] {
            [1, 2, 0]
        } else {
            [1, 0, 2]
        }
    } else if v[0] < v[2] {
        [2, 0, 1]
    } else if v[1] < v[2] {
        [0, 2, 1]
    } else {
        [0, 1, 2]
    }
}
fn decompose(a: &[f32; 16]) -> (bool, [f32; 16], [f32; 16], [f32; 16]) {
    let mut translation = [0.0; 16];
    translation[..3].copy_from_slice(&a[12..15]);
    let basis = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut rows = [[a[0], a[1], a[2]], [a[4], a[5], a[6]], [a[8], a[9], a[10]]];
    let mut scale = [0.0; 16];
    for i in 0..3 {
        scale[i] = fixed::dot(&rows[i], &rows[i]).sqrt();
    }
    let [x, y, z] = descending([scale[0], scale[1], scale[2]]);
    if scale[x] < 0.0001 {
        rows[x] = basis[x];
    }
    rows[x] = fixed::normalize3(&rows[x]);
    if scale[y] < 0.0001 {
        let index = descending([rows[x][0].abs(), rows[x][1].abs(), rows[x][2].abs()])[2];
        rows[y] = fixed::cross(&rows[x], &basis[index]);
    }
    rows[y] = fixed::normalize3(&rows[y]);
    if scale[z] < 0.0001 {
        rows[z] = fixed::cross(&rows[x], &rows[y]);
    }
    rows[z] = fixed::normalize3(&rows[z]);
    let mut rotation = fixed::identity(Fixed::M44);
    for i in 0..3 {
        rotation[i * 4..i * 4 + 3].copy_from_slice(&rows[i]);
    }
    let mut det = determinant(&rotation, Fixed::M44);
    if det < 0.0 {
        scale[x] = -scale[x];
        for v in &mut rotation[x * 4..x * 4 + 3] {
            *v = 0.0 - *v;
        }
        det = -det;
    }
    let error = det - 1.0;
    if error * error > 0.0001 {
        (false, scale, fixed::identity(Fixed::Q), translation)
    } else {
        (true, scale, quaternion::from_matrix(&rotation), translation)
    }
}
fn rotation2(angle: f32) -> (f32, f32) {
    let period = std::f32::consts::TAU;
    let r = angle % period;
    let half = period * 0.5;
    let r = if r.abs() > half {
        r - period.copysign(r)
    } else {
        r
    };
    if r > -1.7453294e-5 && r < 1.7453294e-5 {
        (1.0, 0.0)
    } else if r > 1.570779 && r < 1.5708138 {
        (0.0, 1.0)
    } else if r < -3.1415753 || r > 3.1415753 {
        (-1.0, 0.0)
    } else if r > -1.5708138 && r < -1.570779 {
        (0.0, -1.0)
    } else {
        (r.cos(), r.sin())
    }
}
fn create(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    kind: Fixed,
    p: &[String],
) -> VmResult<[f32; 16]> {
    let name = e.name.as_str();
    let mut r = fixed::identity(kind);
    let dims = if kind == Fixed::M32 { 2 } else { 3 };
    let columns = if dims == 2 { 2 } else { 4 };
    let translation = if dims == 2 { 4 } else { 12 };
    let vector = if dims == 2 { Fixed::V2 } else { Fixed::V3 };
    if name == "CreateTranslation" {
        let values = if p[0] == vector.name() {
            fixed_operand(vm, &args[0], vector)?
        } else {
            let mut v = [0.0; 16];
            for i in 0..dims {
                v[i] = scalar(&args[i])?;
            }
            v
        };
        r[translation..translation + dims].copy_from_slice(&values[..dims]);
    } else if name == "CreateScale" {
        let (values, center_index) = if p[0] == vector.name() {
            (fixed_operand(vm, &args[0], vector)?, 1)
        } else if p.len() >= dims && p[1] == "System.Single" {
            let mut v = [0.0; 16];
            for i in 0..dims {
                v[i] = scalar(&args[i])?;
            }
            (v, dims)
        } else {
            ([scalar(&args[0])?; 16], 1)
        };
        for i in 0..dims {
            r[i * (columns + 1)] = values[i];
        }
        if p.len() > center_index {
            let center = fixed_operand(vm, &args[center_index], vector)?;
            for i in 0..dims {
                r[translation + i] = center[i] * (1.0 - values[i]);
            }
        }
    } else if name == "CreateRotation" {
        let (c, s) = rotation2(scalar(&args[0])?);
        r[..4].copy_from_slice(&[c, s, -s, c]);
        if p.len() == 2 {
            let center = fixed_operand(vm, &args[1], vector)?;
            r[4] = center[0] * (1.0 - c) + center[1] * s;
            r[5] = center[1] * (1.0 - c) - center[0] * s;
        }
    } else if name == "CreateSkew" {
        let x = scalar(&args[0])?.tan();
        let y = scalar(&args[1])?.tan();
        r[1] = y;
        r[2] = x;
        if p.len() == 3 {
            let c = fixed_operand(vm, &args[2], vector)?;
            r[4] = -c[1] * x;
            r[5] = -c[0] * y;
        }
    } else if matches!(
        name,
        "CreateRotationX" | "CreateRotationY" | "CreateRotationZ"
    ) {
        let angle = scalar(&args[0])?;
        let (c, s) = (angle.cos(), angle.sin());
        let (a, b) = match name {
            "CreateRotationX" => (1, 2),
            "CreateRotationY" => (2, 0),
            _ => (0, 1),
        };
        r[a * 4 + a] = c;
        r[a * 4 + b] = s;
        r[b * 4 + a] = -s;
        r[b * 4 + b] = c;
        if p.len() == 2 {
            let center = fixed_operand(vm, &args[1], vector)?;
            r[12 + a] = center[a] * (1.0 - c) + center[b] * s;
            r[12 + b] = center[b] * (1.0 - c) - center[a] * s;
        }
    } else if name == "CreateFromQuaternion" {
        r = from_quaternion(&fixed_operand(vm, &args[0], Fixed::Q)?);
    } else if name == "CreateFromYawPitchRoll" {
        r = from_quaternion(&quaternion::yaw_pitch_roll(
            scalar(&args[0])?,
            scalar(&args[1])?,
            scalar(&args[2])?,
        ));
    } else if name == "CreateFromAxisAngle" {
        let a = fixed_operand(vm, &args[0], Fixed::V3)?;
        let angle = scalar(&args[1])?;
        let (s, c) = (angle.sin(), angle.cos());
        let (x, y, z) = (a[0], a[1], a[2]);
        let (xx, yy, zz, xy, xz, yz) = (x * x, y * y, z * z, x * y, x * z, y * z);
        r = [
            xx + c * (1.0 - xx),
            (xy - c * xy) + s * z,
            (xz - c * xz) - s * y,
            0.0,
            (xy - c * xy) - s * z,
            yy + c * (1.0 - yy),
            (yz - c * yz) + s * x,
            0.0,
            (xz - c * xz) + s * y,
            (yz - c * yz) - s * x,
            zz + c * (1.0 - zz),
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
        ];
    } else if name.starts_with("CreateLook") || name == "CreateWorld" {
        let position = fixed_operand(vm, &args[0], Fixed::V3)?;
        let direction = fixed_operand(vm, &args[1], Fixed::V3)?;
        let up = fixed_operand(vm, &args[2], Fixed::V3)?;
        let mut z = [0.0; 3];
        for i in 0..3 {
            z[i] = if name.starts_with("CreateLookAt") {
                direction[i] - position[i]
            } else {
                direction[i]
            };
        }
        if !name.ends_with("LeftHanded") {
            for value in &mut z {
                *value = 0.0 - *value;
            }
        }
        let z = fixed::normalize3(&z);
        let x = fixed::normalize3(&fixed::cross(&up, &z));
        let y = fixed::cross(&z, &x);
        if name == "CreateWorld" {
            r[..3].copy_from_slice(&x);
            r[4..7].copy_from_slice(&y);
            r[8..11].copy_from_slice(&z);
            r[12..15].copy_from_slice(&position[..3]);
        } else {
            for i in 0..3 {
                r[i * 4] = x[i];
                r[i * 4 + 1] = y[i];
                r[i * 4 + 2] = z[i];
            }
            let neg = [0.0 - position[0], 0.0 - position[1], 0.0 - position[2]];
            r[12] = fixed::dot(&x, &neg);
            r[13] = fixed::dot(&y, &neg);
            r[14] = fixed::dot(&z, &neg);
        }
    } else if matches!(name, "CreateBillboard" | "CreateConstrainedBillboard") {
        let position = fixed_operand(vm, &args[0], Fixed::V3)?;
        let camera = fixed_operand(vm, &args[1], Fixed::V3)?;
        let up = fixed_operand(vm, &args[2], Fixed::V3)?;
        let forward = fixed_operand(vm, &args[3], Fixed::V3)?;
        let mut z = [
            position[0] - camera[0],
            position[1] - camera[1],
            position[2] - camera[2],
        ];
        let square = fixed::dot(&z, &z);
        if square < 0.0001 {
            z = [0.0 - forward[0], 0.0 - forward[1], 0.0 - forward[2]];
        } else {
            let inv = 1.0 / square.sqrt();
            for v in &mut z {
                *v *= inv;
            }
        }
        let (x, y, z) = if name == "CreateConstrainedBillboard" {
            if fixed::dot(&up[..3], &z).abs() > 0.99825466 {
                z.copy_from_slice(&fixed_operand(vm, &args[4], Fixed::V3)?[..3]);
                if fixed::dot(&up[..3], &z).abs() > 0.99825466 {
                    z = if up[2].abs() > 0.99825466 {
                        [1.0, 0.0, 0.0]
                    } else {
                        [0.0, 0.0, -1.0]
                    };
                }
            }
            let x = fixed::normalize3(&fixed::cross(&up, &z));
            let z = fixed::normalize3(&fixed::cross(&x, &up));
            (x, [up[0], up[1], up[2]], z)
        } else {
            let x = fixed::normalize3(&fixed::cross(&up, &z));
            let y = fixed::cross(&z, &x);
            (x, y, z)
        };
        r[..3].copy_from_slice(&x);
        r[4..7].copy_from_slice(&y);
        r[8..11].copy_from_slice(&z);
        r[12..15].copy_from_slice(&position[..3]);
    } else if name == "CreateReflection" || name == "CreateShadow" {
        let plane_index = usize::from(name == "CreateShadow");
        let plane = plane::normalize(fixed_operand(vm, &args[plane_index], Fixed::Plane)?);
        if name == "CreateReflection" {
            let scale = [-2.0 * plane[0], -2.0 * plane[1], -2.0 * plane[2]];
            for i in 0..4 {
                for j in 0..3 {
                    let value = scale[j] * plane[i];
                    r[i * 4 + j] = if i == 3 {
                        value
                    } else {
                        value + if i == j { 1.0 } else { 0.0 }
                    };
                }
            }
        } else {
            let light = fixed_operand(vm, &args[0], Fixed::V3)?;
            let dot = fixed::dot(&plane[..3], &light[..3]);
            r = [0.0; 16];
            for i in 0..4 {
                for j in 0..3 {
                    let value = light[j] * -plane[i];
                    r[i * 4 + j] = if i == 3 {
                        value
                    } else {
                        value + if i == j { dot } else { 0.0 }
                    };
                }
            }
            r[15] = dot;
        }
    } else if name.starts_with("CreateOrthographic") || name.starts_with("CreatePerspective") {
        let values = args.iter().map(scalar).collect::<Result<Vec<_>>>()?;
        let left = name.ends_with("LeftHanded");
        let off = name.contains("OffCenter");
        let perspective = name.starts_with("CreatePerspective");
        let fov = name.contains("FieldOfView");
        let n = values[if off { 4 } else { 2 }];
        let f = values[if off { 5 } else { 3 }];
        if fov && (values[0].is_nan() || values[0] <= 0.0 || values[0] >= std::f32::consts::PI) {
            return Err(
                vm.completion_parameter_error("System.ArgumentOutOfRangeException", "fieldOfView")
            );
        }
        if perspective {
            if n.is_nan() || n <= 0.0 {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "nearPlaneDistance",
                ));
            }
            if f.is_nan() || f <= 0.0 {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "farPlaneDistance",
                ));
            }
            if n >= f {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "nearPlaneDistance",
                ));
            }
        }
        r = [0.0; 16];
        let range = if perspective {
            if f == f32::INFINITY {
                if left {
                    1.0
                } else {
                    -1.0
                }
            } else if left {
                f / (f - n)
            } else {
                f / (n - f)
            }
        } else if left {
            1.0 / (f - n)
        } else {
            1.0 / (n - f)
        };
        r[10] = range;
        r[14] = if left { -range * n } else { range * n };
        if perspective {
            r[11] = if left { 1.0 } else { -1.0 };
        } else {
            r[15] = 1.0;
        }
        if off {
            let x = 1.0 / (values[1] - values[0]);
            let y = 1.0 / (values[3] - values[2]);
            let scale = if perspective { n + n } else { 2.0 };
            r[0] = scale * x;
            r[5] = scale * y;
            let mut sx = (values[0] + values[1]) * x;
            let mut sy = (values[3] + values[2]) * y;
            if !perspective || left {
                sx = -sx;
                sy = -sy;
            }
            let offset = if perspective { 8 } else { 12 };
            r[offset] = sx;
            r[offset + 1] = sy;
        } else if fov {
            r[5] = 1.0 / (values[0] * 0.5).tan();
            r[0] = r[5] / values[1];
        } else {
            let scale = if perspective { n + n } else { 2.0 };
            r[0] = scale / values[0];
            r[5] = scale / values[1];
        }
    } else if name.starts_with("CreateViewport") {
        let v = args.iter().map(scalar).collect::<Result<Vec<_>>>()?;
        let x = v[2] * 0.5;
        let y = v[3] * 0.5;
        r[0] = x;
        r[5] = -y;
        r[10] = if name.ends_with("LeftHanded") {
            v[5] - v[4]
        } else {
            v[4] - v[5]
        };
        r[12] = x + v[0];
        r[13] = y + v[1];
        r[14] = v[4];
    } else {
        return Err(unsupported(e));
    }
    Ok(r)
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    kind: Fixed,
    p: &[String],
    _result: &str,
) -> VmResult<Option<Value>> {
    let name = e.name.as_str();
    let count = kind.count();
    if name.starts_with("Create") {
        let result = create(vm, e, args, kind, p)?;
        return Ok(Some(fixed_value(vm, kind, &result)));
    }
    let a = fixed_operand(vm, &args[0], kind)?;
    if name == "GetDeterminant" {
        return Ok(Some(Value::F32(determinant(&a, kind))));
    }
    if name == "Invert" {
        let ty = vm.builtin_type(kind.name());
        let address = output(vm, &args[1], &ty)?;
        let (success, result) = invert(&a, kind);
        let result = fixed_value(vm, kind, &result);
        vm.write_byref(&address, result)?;
        return Ok(Some(Value::I32(i32::from(success))));
    }
    if name == "Decompose" {
        let vt = vm.builtin_type(Fixed::V3.name());
        let qt = vm.builtin_type(Fixed::Q.name());
        let scale_address = output(vm, &args[1], &vt)?;
        let rotation_address = output(vm, &args[2], &qt)?;
        let translation_address = output(vm, &args[3], &vt)?;
        let (success, scale, rotation, translation) = decompose(&a);
        // CoreCLR writes translation first, then scale, then rotation; aliased outs retain that order.
        let translation = fixed_value(vm, Fixed::V3, &translation);
        vm.write_byref(&translation_address, translation)?;
        let scale = fixed_value(vm, Fixed::V3, &scale);
        vm.write_byref(&scale_address, scale)?;
        let rotation = fixed_value(vm, Fixed::Q, &rotation);
        vm.write_byref(&rotation_address, rotation)?;
        return Ok(Some(Value::I32(i32::from(success))));
    }
    let operation = match name {
        "op_Addition" => "Add",
        "op_Subtraction" => "Subtract",
        "op_Multiply" => "Multiply",
        "op_UnaryNegation" => "Negate",
        name => name,
    };
    let mut r = [0.0; 16];
    match operation {
        "Negate" => {
            for i in 0..count {
                r[i] = 0.0 - a[i];
            }
        }
        "Transpose" => {
            for row in 0..4 {
                for col in 0..4 {
                    r[row * 4 + col] = a[col * 4 + row];
                }
            }
        }
        "Transform" => {
            let q = fixed_operand(vm, &args[1], Fixed::Q)?;
            let (x, y, z) = (q[0] + q[0], q[1] + q[1], q[2] + q[2]);
            let (wx, wy, wz, xx, xy, xz, yy, yz, zz) = (
                q[3] * x,
                q[3] * y,
                q[3] * z,
                q[0] * x,
                q[0] * y,
                q[0] * z,
                q[1] * y,
                q[1] * z,
                q[2] * z,
            );
            let b = [
                [1.0 - yy - zz, xy - wz, xz + wy],
                [xy + wz, 1.0 - xx - zz, yz - wx],
                [xz - wy, yz + wx, 1.0 - xx - yy],
            ];
            for row in 0..4 {
                for col in 0..3 {
                    r[row * 4 + col] = fixed::dot(&a[row * 4..row * 4 + 3], &b[col]);
                }
                r[row * 4 + 3] = a[row * 4 + 3];
            }
        }
        "Multiply" if p[1] == "System.Single" => {
            let b = scalar(&args[1])?;
            for i in 0..count {
                r[i] = a[i] * b;
            }
        }
        "Multiply" => r = multiply(&a, &fixed_operand(vm, &args[1], kind)?, kind),
        "Add" | "Subtract" | "Lerp" => {
            let b = fixed_operand(vm, &args[1], kind)?;
            let t = if operation == "Lerp" {
                scalar(&args[2])?
            } else {
                0.0
            };
            for i in 0..count {
                r[i] = match operation {
                    "Add" => a[i] + b[i],
                    "Subtract" => a[i] - b[i],
                    _ => a[i] * (1.0 - t) + b[i] * t,
                };
            }
        }
        _ => return Err(unsupported(e)),
    }
    Ok(Some(fixed_value(vm, kind, &r)))
}
