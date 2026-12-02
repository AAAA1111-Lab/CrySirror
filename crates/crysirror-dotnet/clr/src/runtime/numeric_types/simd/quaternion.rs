use super::*;

pub(super) fn multiply(a: &[f32], b: &[f32]) -> [f32; 16] {
    let cross = fixed::cross(a, b);
    let dot = fixed::dot(&a[..3], &b[..3]);
    let mut result = [0.0; 16];
    for i in 0..3 {
        result[i] = (a[i] * b[3] + b[i] * a[3]) + cross[i];
    }
    result[3] = a[3] * b[3] - dot;
    result
}
pub(super) fn yaw_pitch_roll(yaw: f32, pitch: f32, roll: f32) -> [f32; 16] {
    let (sr, cr) = ((roll * 0.5).sin(), (roll * 0.5).cos());
    let (sp, cp) = ((pitch * 0.5).sin(), (pitch * 0.5).cos());
    let (sy, cy) = ((yaw * 0.5).sin(), (yaw * 0.5).cos());
    let mut result = [0.0; 16];
    result[..4].copy_from_slice(&[
        cy * sp * cr + sy * cp * sr,
        sy * cp * cr - cy * sp * sr,
        cy * cp * sr - sy * sp * cr,
        cy * cp * cr + sy * sp * sr,
    ]);
    result
}
pub(super) fn from_matrix(m: &[f32; 16]) -> [f32; 16] {
    let trace = m[0] + m[5] + m[10];
    let mut result = [0.0; 16];
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt();
        result[3] = s * 0.5;
        let s = 0.5 / s;
        result[0] = (m[6] - m[9]) * s;
        result[1] = (m[8] - m[2]) * s;
        result[2] = (m[1] - m[4]) * s;
    } else if m[0] >= m[5] && m[0] >= m[10] {
        let s = ((1.0 + m[0]) - m[5] - m[10]).sqrt();
        let inverse = 0.5 / s;
        result[0] = 0.5 * s;
        result[1] = (m[1] + m[4]) * inverse;
        result[2] = (m[2] + m[8]) * inverse;
        result[3] = (m[6] - m[9]) * inverse;
    } else if m[5] > m[10] {
        let s = ((1.0 + m[5]) - m[0] - m[10]).sqrt();
        let inverse = 0.5 / s;
        result[0] = (m[4] + m[1]) * inverse;
        result[1] = 0.5 * s;
        result[2] = (m[9] + m[6]) * inverse;
        result[3] = (m[8] - m[2]) * inverse;
    } else {
        let s = ((1.0 + m[10]) - m[0] - m[5]).sqrt();
        let inverse = 0.5 / s;
        result[0] = (m[8] + m[2]) * inverse;
        result[1] = (m[9] + m[6]) * inverse;
        result[2] = 0.5 * s;
        result[3] = (m[1] - m[4]) * inverse;
    }
    result
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    _result: &str,
) -> VmResult<Option<Value>> {
    let name = e.name.as_str();
    let mut result = [0.0; 16];
    if name == "CreateFromYawPitchRoll" {
        result = yaw_pitch_roll(scalar(&args[0])?, scalar(&args[1])?, scalar(&args[2])?);
    } else if name == "CreateFromRotationMatrix" {
        result = from_matrix(&fixed_operand(vm, &args[0], Fixed::M44)?);
    } else if name == "CreateFromAxisAngle" {
        let axis = fixed_operand(vm, &args[0], Fixed::V3)?;
        let angle = scalar(&args[1])? * 0.5;
        let sin = angle.sin();
        for i in 0..3 {
            result[i] = axis[i] * sin;
        }
        result[3] = angle.cos();
    } else {
        let a = fixed_operand(vm, &args[0], Fixed::Q)?;
        let operation = match name {
            "op_Addition" => "Add",
            "op_Subtraction" => "Subtract",
            "op_Multiply" => "Multiply",
            "op_Division" => "Divide",
            "op_UnaryNegation" => "Negate",
            name => name,
        };
        if p.len() == 1 {
            let length = if operation == "Normalize" {
                fixed::dot(&a[..4], &a[..4]).sqrt()
            } else if operation == "Inverse" {
                fixed::dot(&a[..4], &a[..4])
            } else {
                1.0
            };
            for i in 0..4 {
                result[i] = match operation {
                    "Negate" => 0.0 - a[i],
                    "Conjugate" => {
                        if i == 3 {
                            a[i]
                        } else {
                            -a[i]
                        }
                    }
                    "Normalize" => a[i] / length,
                    "Inverse" => {
                        if i == 3 {
                            a[i] / length
                        } else {
                            -a[i] / length
                        }
                    }
                    _ => return Err(unsupported(e)),
                };
            }
        } else if p[1] == "System.Single" {
            let b = scalar(&args[1])?;
            for i in 0..4 {
                result[i] = match operation {
                    "Multiply" => a[i] * b,
                    "Divide" => a[i] / b,
                    _ => return Err(unsupported(e)),
                };
            }
        } else if p[1] == Fixed::V4.name() {
            let b = fixed_operand(vm, &args[1], Fixed::V4)?;
            for i in 0..4 {
                result[i] = a[i] * b[i];
            }
        } else {
            let b = fixed_operand(vm, &args[1], Fixed::Q)?;
            match operation {
                "Dot" => return Ok(Some(Value::F32(fixed::dot(&a[..4], &b[..4])))),
                "Multiply" => result = multiply(&a, &b),
                "Concatenate" => result = multiply(&b, &a),
                "Divide" => {
                    let inverse = 1.0 / fixed::dot(&b[..4], &b[..4]);
                    let mut conjugate = [0.0; 16];
                    for i in 0..4 {
                        conjugate[i] = if i == 3 {
                            b[i] * inverse
                        } else {
                            -b[i] * inverse
                        };
                    }
                    result = multiply(&a, &conjugate);
                }
                "Add" | "Subtract" => {
                    for i in 0..4 {
                        result[i] = if operation == "Add" {
                            a[i] + b[i]
                        } else {
                            a[i] - b[i]
                        };
                    }
                }
                "Lerp" => {
                    let t = scalar(&args[2])?;
                    let s = 1.0 - t;
                    let same = fixed::dot(&a[..4], &b[..4]) >= 0.0;
                    for i in 0..4 {
                        result[i] = if same {
                            s * a[i] + t * b[i]
                        } else {
                            s * a[i] - t * b[i]
                        };
                    }
                    let inverse = 1.0 / fixed::dot(&result[..4], &result[..4]).sqrt();
                    for item in &mut result[..4] {
                        *item *= inverse;
                    }
                }
                "Slerp" => {
                    let t = scalar(&args[2])?;
                    let mut cosine = fixed::dot(&a[..4], &b[..4]);
                    let flip = cosine < 0.0;
                    if flip {
                        cosine = -cosine;
                    }
                    let (s1, s2) = if cosine > 0.999999 {
                        (1.0 - t, if flip { -t } else { t })
                    } else {
                        let omega = cosine.acos();
                        let inverse = 1.0 / omega.sin();
                        (
                            ((1.0 - t) * omega).sin() * inverse,
                            if flip {
                                -(t * omega).sin() * inverse
                            } else {
                                (t * omega).sin() * inverse
                            },
                        )
                    };
                    for i in 0..4 {
                        result[i] = s1 * a[i] + s2 * b[i];
                    }
                }
                _ => return Err(unsupported(e)),
            }
        }
    }
    Ok(Some(fixed_value(vm, Fixed::Q, &result)))
}
