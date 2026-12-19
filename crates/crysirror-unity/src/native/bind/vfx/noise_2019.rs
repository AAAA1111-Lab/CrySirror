// SPDX-License-Identifier: MPL-2.0
//! Unity 2019 VFX CPU value noise, distinct from Mathf.PerlinNoise.
use super::{Runtime, Shared, f32_arg, host, on};
#[cfg(test)]
use crysirror_dotnet::clr::Value;

mod cellular;
mod perlin;
mod voro;

// Win64 Mono: all 16 icall signatures are identical after the 2019.3
// namespace move. Only bind the exact owner present in each verified DLL.
const EXPERIMENTAL: &str = "UnityEngine.Experimental.VFX.VFXExpressionNoise";
const RELEASED: &str = "UnityEngine.VFX.VFXExpressionNoise";

fn noise_type(version: &str) -> Option<&'static str> {
    match version {
        "2019.1.15f1" | "2019.2.23f1" => Some(EXPERIMENTAL),
        "2019.3.17f1" | "2019.4.9f1" | "2019.4.41f2" => Some(RELEASED),
        _ => None,
    }
}

fn retail_floor(x: f32) -> f32 {
    // cvtps2dq (nearest-even, integer indefinite on overflow), then <= floor.
    let r = x.round_ties_even();
    let trunc = if (-2147483648.0..2147483648.0).contains(&r) {
        r as i32
    } else {
        i32::MIN
    };
    let r = trunc as f32;
    if x < r { r - 1.0 } else { r }
}

fn value_noise_1d(x: f32) -> [f32; 2] {
    // KKS 2b8d70 lattice hash and analytic derivative.
    let y = retail_floor(x);
    let t = x - y;
    let h = |v: f32| {
        let v = (v - retail_floor(v * f32::from_bits(0x3c66c2b4)) * 71.) + 26.;
        let v = ((v * v) * (161. * 161.)) * f32::from_bits(0x3a89ce48);
        v - retail_floor(v)
    };
    let a = h(y);
    let d = h(y + 1.) - a;
    let q = (6. * t - 15.) * t + 10.;
    let fade = (q * t) * (t * t);
    let derived = ((30. * t - 60.) * t + 30.) * (t * t);
    [a + fade * d, derived * d]
}

fn value_noise_2d(x: f32, y: f32) -> [f32; 3] {
    // KKS 2b93c0. Interpolation order is part of the reference bits.
    let ix = retail_floor(x);
    let iy = retail_floor(y);
    let fade = |t: f32| {
        let q = (6. * t - 15.) * t + 10.;
        [(q * t) * (t * t), ((30. * t - 60.) * t + 30.) * (t * t)]
    };
    let h = |x: f32, y: f32| {
        let wrap = |v| v - retail_floor(v * f32::from_bits(0x3c66c2b4)) * 71.;
        let x = wrap(x) + 26.;
        let y = wrap(y) + 161.;
        let v = ((x * x) * (y * y)) * f32::from_bits(0x3a89ce48);
        v - retail_floor(v)
    };
    let [fx, dx] = fade(x - ix);
    let [fy, dy] = fade(y - iy);
    let [a, b, c, d] = [
        h(ix, iy),
        h(ix + 1., iy),
        h(ix, iy + 1.),
        h(ix + 1., iy + 1.),
    ];
    let aa = a + (c - a) * fy;
    let bb = b + (d - b) * fy;
    let cc = a + (b - a) * fx;
    let dd = c + (d - c) * fx;
    [aa + (bb - aa) * fx, (bb - aa) * dx, (dd - cc) * dy]
}

// KKS 2ba220: value interpolation and three analytic derivatives.
fn value_noise_3d(x: f32, y: f32, z: f32) -> [f32; 4] {
    let ix = retail_floor(x);
    let iy = retail_floor(y);
    let iz = retail_floor(z);
    let fade = |t: f32| {
        let q = (6. * t - 15.) * t + 10.;
        [(t * t * t) * q, ((30. * t - 60.) * t + 30.) * (t * t)]
    };
    let w = |v: f32| v - retail_floor(v * f32::from_bits(0x3c6d7304)) * 69.;
    let next = |v: f32| if v <= 67.5 { v + 1. } else { 0. };
    let xs = [w(ix), next(w(ix))];
    let ys = [w(iy), next(w(iy))];
    let zs = [w(iz), next(w(iz))];
    let h = |x: usize, y: usize, z: usize| {
        let x = xs[x] + 50.;
        let y = ys[y] + 161.;
        let z = zs[z];
        let inv = 1. / (z * f32::from_bits(0x42420066) + f32::from_bits(0x441ed31e));
        let v = ((x * x) * (y * y)) * inv;
        v - retail_floor(v)
    };
    let [fx, dx] = fade(x - ix);
    let [fy, dy] = fade(y - iy);
    let [fz, dz] = fade(z - iz);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let [a, b, c, d] = std::array::from_fn(|i| lerp(h(i % 2, i / 2, 0), h(i % 2, i / 2, 1), fz));
    let aa = lerp(a, c, fy);
    let bb = lerp(b, d, fy);
    let cc = lerp(a, b, fx);
    let dd = lerp(c, d, fx);
    let zlow = lerp(
        lerp(h(0, 0, 0), h(0, 1, 0), fy),
        lerp(h(1, 0, 0), h(1, 1, 0), fy),
        fx,
    );
    let zhi = lerp(
        lerp(h(0, 0, 1), h(0, 1, 1), fy),
        lerp(h(1, 0, 1), h(1, 1, 1), fy),
        fx,
    );
    [
        lerp(aa, bb, fx),
        (bb - aa) * dx,
        (dd - cc) * dy,
        (zhi - zlow) * dz,
    ]
}
// KKS 2ab4c0: three transposed 2D fields; subtract before normalizing.
fn curl_value_3d(x: f32, y: f32, z: f32, mut f: f32, n: i32, p: f32, l: f32) -> [f32; 3] {
    let coords = [[z, y], [x + 100., z + 100.], [y + 200., x + 200.]];
    let mut v = [[0.; 2]; 3];
    let mut a = 1.;
    let mut sum = 0.;
    for _ in 0..n {
        for i in 0..3 {
            let h = value_noise_2d(coords[i][0] * f, coords[i][1] * f);
            v[i][0] += a * h[1];
            v[i][1] += a * h[2];
        }
        f *= l;
        sum += a;
        a *= p;
    }
    [
        (v[2][0] - v[1][1]) / sum,
        (v[0][0] - v[2][1]) / sum,
        (v[1][0] - v[0][1]) / sum,
    ]
}

fn octaves<const N: usize>(
    mut frequency: f32,
    octaves: i32,
    persistence: f32,
    lacunarity: f32,
    sample: impl Fn(f32) -> [f32; N],
) -> [f32; N] {
    // KKS 2ab6b0/2ab7d0 accumulate all output channels with the same
    // amplitude. They do not multiply the derivative by frequency.
    // No samples produces 0/0 rather than a stand-in zero.
    let mut sum = [0.; N];
    let mut total = 0.;
    let mut amplitude = 1.;
    for _ in 0..octaves {
        let v = sample(frequency);
        frequency *= lacunarity;
        total += amplitude;
        for i in 0..N {
            sum[i] += amplitude * v[i];
        }
        amplitude *= persistence;
    }
    sum.map(|a| a / total)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(owner) = noise_type(&e.unity_version) else {
        return;
    };
    cellular::install(vm, e, owner);
    perlin::install(vm, e, owner);
    voro::install(vm, e, owner);
    for (kind, method) in [
        "GenerateValueNoise1D_Injected",
        "GenerateValueNoise2D_Injected",
        "GenerateValueCurlNoise2D_Injected",
        "GenerateValueNoise3D_Injected",
        "GenerateValueCurlNoise3D_Injected",
    ]
    .into_iter()
    .enumerate()
    {
        on(vm, e, owner, &[method], 6, true, move |e, vm, a| {
            let count = a[2].as_i32()?;
            if count > 4096 {
                return Err(host("VFX noise octave workload exceeds 4096"));
            }
            let f = f32_arg(&a[1])?;
            let p = f32_arg(&a[3])?;
            let l = f32_arg(&a[4])?;
            let value = if kind == 0 {
                let x = f32_arg(&a[0])?;
                let out = octaves(f, count, p, l, |f| value_noise_1d(x * f));
                e.layouts.make(vm, "UnityEngine.Vector2", &out)?
            } else if kind >= 3 {
                let n = e.layouts.vec3(vm, &a[0])?;
                if kind == 3 {
                    let out = octaves(f, count, p, l, |f| {
                        value_noise_3d(n.x * f, n.y * f, n.z * f)
                    });
                    e.layouts.make(vm, "UnityEngine.Vector4", &out)?
                } else {
                    let out = curl_value_3d(n.x, n.y, n.z, f, count, p, l);
                    e.layouts.make(vm, "UnityEngine.Vector3", &out)?
                }
            } else {
                let n = e.layouts.vec2(vm, &a[0])?;
                if kind == 1 {
                    let out = octaves(f, count, p, l, |f| value_noise_2d(n.x * f, n.y * f));
                    e.layouts.make(vm, "UnityEngine.Vector3", &out)?
                } else {
                    let [dx, dy] = octaves(f, count, p, l, |f| {
                        let [_, dx, dy] = value_noise_2d(n.x * f, n.y * f);
                        [dx, dy]
                    });
                    // KKS 2ab380 swaps and signs the totals, not each
                    // sample (important for an original negative zero).
                    e.layouts.make(vm, "UnityEngine.Vector2", &[dy, -dx])?
                }
            };
            crate::native::math::put(vm, &a[5], value)?;
            Ok(None)
        });
    }
}

#[cfg(test)]
#[test]
#[ignore = "installed Koikatsu Sunshine 2019.4.9f1 VFXModule and CoreModule"]
fn installed_kks_2019_value_noise_1d() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    check_value("2019.4.9f1", &dir, RELEASED)
}

#[cfg(test)]
fn check_value(version: &str, dir: &std::path::Path, owner: &str) -> anyhow::Result<()> {
    let core = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(core.join("mscorlib.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let vfx = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.VFXModule.dll"))?)?;
    let e = crate::native::session::empty_engine(version, [640, 480]);
    crate::native::bind::install(&mut vm, &e);
    for (octaves, expected) in [
        (0, [f32::NAN, f32::NAN]),
        (1, [0.734552622, 0.00824779272]),
        (2, [0.630047321, -0.00451098802]),
        (3, [0.626217842, -0.0980787352]),
        (4, [0.618763864, -0.0863760859]),
    ] {
        let v = vm
            .invoke_static(
                vfx,
                owner,
                "GenerateValueNoise1D",
                &[
                    Value::F32(-1.875),
                    Value::F32(0.5),
                    Value::I32(octaves),
                    Value::F32(0.65),
                    Value::F32(2.2),
                ],
            )?
            .unwrap();
        let v = e.layouts.vec2(&mut vm, &v)?.to_array();
        for (value, expected) in v.into_iter().zip(expected) {
            assert!(
                value.to_bits() == expected.to_bits() || (value.is_nan() && expected.is_nan()),
                "octaves {octaves}: {value} != {expected}"
            );
        }
    }
    let input = e
        .layouts
        .make(&mut vm, "UnityEngine.Vector2", &[-1.875, 1.6500001])?;
    for (name, ty, expected) in [
        (
            "GenerateValueNoise2D",
            "UnityEngine.Vector3",
            &[0.327824533_f32, -0.223436505, -0.139594898][..],
        ),
        (
            "GenerateValueCurlNoise2D",
            "UnityEngine.Vector2",
            &[-0.139594898_f32, 0.223436505][..],
        ),
    ] {
        let v = vm
            .invoke_static(
                vfx,
                owner,
                name,
                &[
                    input.clone(),
                    Value::F32(0.5),
                    Value::I32(4),
                    Value::F32(0.65),
                    Value::F32(2.2),
                ],
            )?
            .unwrap();
        let out = e.layouts.read(&mut vm, ty, &v)?;
        for (actual, expected) in out.into_iter().zip(expected) {
            assert_eq!(actual.to_bits(), expected.to_bits(), "{name}");
        }
    }
    let input = e
        .layouts
        .make(&mut vm, "UnityEngine.Vector3", &[-1.875, 1.6500001, 0.])?;
    for (name, ty, expected) in [
        (
            "GenerateValueNoise3D",
            "UnityEngine.Vector4",
            &[0.371649623_f32, -0.156387061, 0.0177189894, 0.][..],
        ),
        (
            "GenerateValueCurlNoise3D",
            "UnityEngine.Vector3",
            &[0.0174418408_f32, 0.0569133461, 0.324883938][..],
        ),
    ] {
        let v = vm
            .invoke_static(
                vfx,
                owner,
                name,
                &[
                    input.clone(),
                    Value::F32(0.5),
                    Value::I32(4),
                    Value::F32(0.65),
                    Value::F32(2.2),
                ],
            )?
            .unwrap();
        let out = e.layouts.read(&mut vm, ty, &v)?;
        for (actual, expected) in out.into_iter().zip(expected) {
            assert_eq!(actual.to_bits(), expected.to_bits(), "{name}");
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn noise_namespace_tracks_the_player_release() {
    for (version, experimental, released) in [
        ("2018.4.36f1", false, false),
        ("2019.1.15f1", true, false),
        ("2019.2.23f1", true, false),
        ("2019.3.17f1", false, true),
        ("2019.4.9f1", false, true),
        ("2019.4.41f2", false, true),
        ("2020.1.0f1", false, false),
    ] {
        let e = crate::native::session::empty_engine(version, [640, 480]);
        let mut vm = Runtime::new();
        install(&mut vm, &e);
        for (ty, expected) in [(EXPERIMENTAL, experimental), (RELEASED, released)] {
            for (method, argc) in [
                ("GenerateValueNoise1D_Injected", 6),
                ("GeneratePerlinCurlNoise2D_Injected", 6),
                ("GenerateCellularNoise3D_Injected", 6),
                ("GenerateVoroNoise2D_Injected", 4),
            ] {
                assert_eq!(
                    vm.has_named_binding(ty, method, argc, true),
                    expected,
                    "{version}: {ty}::{method}"
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires UNITY_MONO_FRAMEWORKS/<version> and UNITY_MODULES_2019/mscorlib.dll"]
fn standalone_mono_vfx_noise() -> anyhow::Result<()> {
    // Replay the 2019.4.9f1 CPU vectors through each player assembly's CIL.
    // This checks managed dispatch, not native code equality between builds.
    use anyhow::Context;
    let root = std::path::PathBuf::from(std::env::var("UNITY_MONO_FRAMEWORKS")?);
    for version in [
        "2019.1.15f1",
        "2019.2.23f1",
        "2019.3.17f1",
        "2019.4.9f1",
        "2019.4.41f2",
    ] {
        let dir = root.join(version);
        let ty = noise_type(version).unwrap();
        check_value(version, &dir, ty).context(version)?;
        perlin::check_perlin(version, &dir, ty).context(version)?;
        cellular::check_cellular(version, &dir, ty).context(version)?;
        voro::check_voro(version, &dir, ty).context(version)?;
    }
    Ok(())
}
