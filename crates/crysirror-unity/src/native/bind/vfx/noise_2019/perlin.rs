// SPDX-License-Identifier: MPL-2.0
//! Unity 2019.4.9f1 VFX Perlin gradients and analytic derivatives. The
//! pointer-free math differs from the public Mathf.PerlinNoise.
use super::{Runtime, Shared, f32_arg, host, octaves, on, retail_floor};

fn perlin_grad(x: f32, y: f32) -> [f32; 2] {
    let wrap = |x| x - retail_floor(x * f32::from_bits(0x3c66c2b4)) * 71.;
    let a = wrap(x) + 26.;
    let b = wrap(y) + 161.;
    let h = (a * a) * (b * b);
    let t = |bits| {
        let f = h * f32::from_bits(bits);
        f - retail_floor(f) - f32::from_bits(0x3efffeb0)
    };
    let a = t(0x3a89ce48);
    let b = t(0x3acbdc41);
    let n = a * a + b * b;
    let r = (1. / n.sqrt() * f32::from_bits(0x3f7ffffd)).min(f32::MAX);
    let coeff = (f32::from_bits(0x40400001) - (n * r) * r) * (0.5 * r);
    [a * coeff, b * coeff]
}
fn f(t: f32) -> [f32; 2] {
    let sq = t * t;
    [
        (((6. * t - 15.) * t + 10.) * t) * sq,
        ((30. * t - 60.) * t + 30.) * sq,
    ]
}
fn p1(x: f32) -> [f32; 2] {
    let i = retail_floor(x);
    let t = x - i;
    let g0 = perlin_grad(i, 0.)[0];
    let g1 = perlin_grad(i + 1., 0.)[0];
    let a = t * g0;
    let b = (t - 1.) * g1;
    let diff = b - a;
    let [s, d] = f(t);
    [(a + diff * s) * 2., (g0 + (g1 - g0) * s + d * diff) * 2.]
}
fn p2(x: f32, y: f32) -> [f32; 3] {
    let i = retail_floor(x);
    let j = retail_floor(y);
    let tx = x - i;
    let ty = y - j;
    let grad: [[_; 2]; 4] =
        std::array::from_fn(|k| perlin_grad(i + (k % 2) as f32, j + (k / 2) as f32));
    let dot: [_; 4] = std::array::from_fn(|k| {
        (tx - (k % 2) as f32) * grad[k][0] + (ty - (k / 2) as f32) * grad[k][1]
    });
    let [sx, dx] = f(tx);
    let [sy, dy] = f(ty);
    let interp =
        |[a, b, c, d]: [f32; 4]| a + ((b - a) * sx + (c - a) * sy) + ((a - b) - (c - d)) * sx * sy;
    let [a, b, c, d] = dot;
    let u = (a - b) - (c - d);
    let gx = (b - a + u * sy) * dx + interp(grad.map(|g| g[0]));
    let gy = (c - a + u * sx) * dy + interp(grad.map(|g| g[1]));
    let scale = f32::from_bits(0x3fb504f3);
    [interp(dot) * scale, gx * scale, gy * scale]
}
fn p3(x: f32, y: f32, z: f32) -> [f32; 4] {
    let w = |v| v - retail_floor(v * f32::from_bits(0x3c6d7304)) * 69.;
    let next = |v| if v <= 67.5 { v + 1. } else { 0. };
    let cell = [retail_floor(x), retail_floor(y), retail_floor(z)];
    let a = cell.map(w);
    let b = a.map(next);
    let phases = [x - cell[0], y - cell[1], z - cell[2]];
    let [fx, fy, fz] = phases.map(f);
    let factors = [0x42420066, 0x42829697, 0x427fbd08];
    let bases = [0x441ed31e, 0x442a96e1, 0x44273b4c];
    let mut g = [[0.; 3]; 8];
    let mut dot = [0.; 8];
    for (k, row) in g.iter_mut().enumerate() {
        let h: [_; 3] = std::array::from_fn(|i| if k & (1 << i) != 0 { b[i] } else { a[i] });
        let a = h[0] + 50.;
        let b = h[1] + 161.;
        let hash = (a * a) * (b * b);
        let delta: [f32; 3] =
            std::array::from_fn(|i| phases[i] - u8::from(k & (1 << i) != 0) as f32);
        let v: [f32; 3] = std::array::from_fn(|i| {
            let q = hash * (1. / (h[2] * f32::from_bits(factors[i]) + f32::from_bits(bases[i])));
            q - retail_floor(q) - f32::from_bits(0x3efffeb0)
        });
        let len = (v[0] * v[0] + v[1] * v[1]) + v[2] * v[2];
        let r = (1. / len.sqrt() * f32::from_bits(0x3f7ffffd)).min(f32::MAX);
        let r = (f32::from_bits(0x40400001) - (len * r) * r) * (0.5 * r);
        *row = v.map(|v| v * r);
        dot[k] = (row[0] * delta[0] + row[1] * delta[1]) + row[2] * delta[2];
    }
    let l = |a, b, t| a + (b - a) * t;
    let reduced = |v: [f32; 8]| std::array::from_fn::<_, 4, _>(|i| l(v[i], v[i + 4], fz[0]));
    let interp2 = |[a, b, c, d]: [f32; 4]| l(l(a, c, fy[0]), l(b, d, fy[0]), fx[0]);
    let [a, b, c, d] = reduced(dot);
    let ix = l(b, d, fy[0]) - l(a, c, fy[0]);
    let iy = l(c, d, fx[0]) - l(a, b, fx[0]);
    let iz = interp2([dot[4], dot[5], dot[6], dot[7]]) - interp2([dot[0], dot[1], dot[2], dot[3]]);
    let derivative: [f32; 3] = std::array::from_fn(|k| interp2(reduced(g.map(|p| p[k]))));
    [
        interp2([a, b, c, d]),
        derivative[0] + ix * fx[1],
        derivative[1] + iy * fy[1],
        derivative[2] + iz * fz[1],
    ]
    .map(|v| v * f32::from_bits(0x3f93cd3a))
}

fn curl3(
    x: f32,
    y: f32,
    z: f32,
    mut frequency: f32,
    n: i32,
    p: f32,
    l: f32,
    sample: fn(f32, f32) -> [f32; 3],
) -> [f32; 3] {
    // 2BAE20 -> 2AB4C0 projects into zy/xz/yx with the original coordinate
    // offsets BEFORE frequency scaling. Subtract before normalizing.
    let coords = [[z, y], [x + 100., z + 100.], [y + 200., x + 200.]];
    let mut derivatives = [[0.; 2]; 3];
    let mut weight = 1.;
    let mut total = 0.;
    for _ in 0..n {
        for (i, [a, b]) in coords.into_iter().enumerate() {
            let [_, dx, dy] = sample(a * frequency, b * frequency);
            derivatives[i][0] += weight * dx;
            derivatives[i][1] += weight * dy;
        }
        frequency *= l;
        total += weight;
        weight *= p;
    }
    let [a, b, c] = derivatives;
    [
        (c[0] - b[1]) / total,
        (a[0] - c[1]) / total,
        (b[0] - a[1]) / total,
    ]
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, owner: &str) {
    install_family(
        vm,
        e,
        owner,
        [
            "GeneratePerlinNoise1D_Injected",
            "GeneratePerlinNoise2D_Injected",
            "GeneratePerlinNoise3D_Injected",
            "GeneratePerlinCurlNoise2D_Injected",
            "GeneratePerlinCurlNoise3D_Injected",
        ],
        p1,
        p2,
        p3,
    );
}

pub(super) fn install_family(
    vm: &mut Runtime,
    e: &Shared,
    owner: &str,
    methods: [&str; 5],
    sample1: fn(f32) -> [f32; 2],
    sample2: fn(f32, f32) -> [f32; 3],
    sample3: fn(f32, f32, f32) -> [f32; 4],
) {
    for (kind, method) in methods.into_iter().enumerate() {
        on(vm, e, owner, &[method], 6, true, move |e, vm, a| {
            let count = a[2].as_i32()?;
            if count > 4096 {
                return Err(host("VFX noise octave workload exceeds 4096"));
            }
            let f = f32_arg(&a[1])?;
            let p = f32_arg(&a[3])?;
            let l = f32_arg(&a[4])?;
            let value = match kind {
                0 => {
                    let x = f32_arg(&a[0])?;
                    let out = octaves(f, count, p, l, |f| sample1(x * f));
                    e.layouts.make(vm, "UnityEngine.Vector2", &out)?
                }
                1 | 3 => {
                    let n = e.layouts.vec2(vm, &a[0])?;
                    let result = octaves(f, count, p, l, |f| sample2(n.x * f, n.y * f));
                    if kind == 1 {
                        e.layouts.make(vm, "UnityEngine.Vector3", &result)?
                    } else {
                        e.layouts
                            .make(vm, "UnityEngine.Vector2", &[result[2], -result[1]])?
                    }
                }
                2 | 4 => {
                    let n = e.layouts.vec3(vm, &a[0])?;
                    if kind == 2 {
                        let result =
                            octaves(f, count, p, l, |f| sample3(n.x * f, n.y * f, n.z * f));
                        e.layouts.make(vm, "UnityEngine.Vector4", &result)?
                    } else {
                        let result = curl3(n.x, n.y, n.z, f, count, p, l, sample2);
                        e.layouts.make(vm, "UnityEngine.Vector3", &result)?
                    }
                }
                _ => unreachable!(),
            };
            crate::native::math::put(vm, &a[5], value)?;
            Ok(None)
        });
    }
}

#[test]
#[ignore = "requires installed KKS 2019.4.9f1 VFXModule and CoreModule"]
fn installed_kks_2019_perlin_and_curl_noise() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    check_perlin("2019.4.9f1", &dir, super::RELEASED)
}

#[cfg(test)]
pub(super) fn check_perlin(
    version: &str,
    dir: &std::path::Path,
    owner: &str,
) -> anyhow::Result<()> {
    use crysirror_dotnet::clr::Value;
    let core = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(core.join("mscorlib.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let vfx = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.VFXModule.dll"))?)?;
    let e = crate::native::session::empty_engine(version, [640, 480]);
    crate::native::bind::install(&mut vm, &e);
    let one = Value::F32(-0.375);
    let two = e
        .layouts
        .make(&mut vm, "UnityEngine.Vector2", &[-0.375, 0.55])?;
    let three = e
        .layouts
        .make(&mut vm, "UnityEngine.Vector3", &[-0.375, 0.55, 0.5])?;
    for (method, input, output, expected) in [
        (
            "GeneratePerlinNoise1D",
            one,
            "UnityEngine.Vector2",
            &[-0.200414062, 0.15210332][..],
        ),
        (
            "GeneratePerlinNoise2D",
            two.clone(),
            "UnityEngine.Vector3",
            &[0.0771829188, 0.5591501, 0.827628851][..],
        ),
        (
            "GeneratePerlinNoise3D",
            three.clone(),
            "UnityEngine.Vector4",
            &[0.00550863473, -0.340713114, -0.21280615, -0.342672795][..],
        ),
        (
            "GeneratePerlinCurlNoise2D",
            two,
            "UnityEngine.Vector2",
            &[0.827628851, -0.5591501][..],
        ),
        (
            "GeneratePerlinCurlNoise3D",
            three,
            "UnityEngine.Vector3",
            &[-0.274687558, 0.182203397, 0.685722768][..],
        ),
    ] {
        for n in [0, 4] {
            let output_value = vm
                .invoke_static(
                    vfx,
                    owner,
                    method,
                    &[
                        input.clone(),
                        Value::F32(0.5),
                        Value::I32(n),
                        Value::F32(0.65),
                        Value::F32(2.2),
                    ],
                )?
                .unwrap();
            let actual = e.layouts.read(&mut vm, output, &output_value)?;
            for (r, v) in actual.into_iter().zip(expected) {
                if n == 0 {
                    assert!(r.is_nan(), "{method} zero octaves: {r}");
                } else {
                    // Portable sqrt, unlike the platform SSE rsqrt seed used
                    // before the original Newton correction.
                    assert!((r - v).abs() < 1.0e-6, "{method}: {r} != {v}");
                }
            }
        }
    }
    Ok(())
}
