// SPDX-License-Identifier: MPL-2.0
//! KKS Cellular nearest-jittered-corner distance and analytic derivative.
//! Unlike the engine's Voro entrypoint, this samples four or eight corners.
use super::{Runtime, Shared, perlin, retail_floor};

fn jitter(h: f32, amount: f32) -> f32 {
    let x = (h - retail_floor(h)) * 2. - 1.;
    let sign = if x < 0. {
        -1.
    } else if x > 0. {
        1.
    } else {
        0.
    };
    ((x * x) * x - sign) * amount
}
fn c2(x: f32, y: f32) -> [f32; 3] {
    let i = retail_floor(x);
    let j = retail_floor(y);
    let tx = x - i;
    let ty = y - j;
    let mut best = [f32::INFINITY; 3];
    for k in 0..4 {
        let a = (k % 2) as f32;
        let b = (k / 2) as f32;
        let wrap = |v| v - retail_floor(v * f32::from_bits(0x3c66c2b4)) * 71.;
        let u = wrap(i + a) + 26.;
        let v = wrap(j + b) + 161.;
        let h = (u * u) * (v * v);
        let dx = tx - (a + jitter(h * f32::from_bits(0x3a89ce48), 0.25));
        let dy = ty - (b + jitter(h * f32::from_bits(0x3acbdc41), 0.25));
        let d = dx * dx + dy * dy;
        if best[0] < d {
            continue;
        }
        best = [d, dx * 2., dy * 2.];
    }
    best.map(|d| d * f32::from_bits(0x3f638e39))
}
fn c3(x: f32, y: f32, z: f32) -> [f32; 4] {
    let w = |v| v - retail_floor(v * f32::from_bits(0x3c6d7304)) * 69.;
    let next = |v| if v <= 67.5 { v + 1. } else { 0. };
    let cell = [retail_floor(x), retail_floor(y), retail_floor(z)];
    let a = cell.map(w);
    let b = a.map(next);
    let phases = [x - cell[0], y - cell[1], z - cell[2]];
    let factors = [0x42420066, 0x42829697, 0x427fbd08];
    let bases = [0x441ed31e, 0x442a96e1, 0x44273b4c];
    let mut best = [f32::INFINITY; 4];
    for k in 0..8 {
        let h: [_; 3] = std::array::from_fn(|i| if k & (1 << i) != 0 { b[i] } else { a[i] });
        let u = h[0] + 50.;
        let v = h[1] + 161.;
        let hash = (u * u) * (v * v);
        let delta: [f32; 3] = std::array::from_fn(|i| {
            let j = hash * (1. / (h[2] * f32::from_bits(factors[i]) + f32::from_bits(bases[i])));
            phases[i] - (jitter(j, f32::from_bits(0x3e2aaaab)) + u8::from(k & (1 << i) != 0) as f32)
        });
        let d = (delta[0] * delta[0] + delta[1] * delta[1]) + delta[2] * delta[2];
        if best[0] < d {
            continue;
        }
        best = [d, delta[0] * 2., delta[1] * 2., delta[2] * 2.];
    }
    best.map(|d| d * 0.75)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, owner: &str) {
    perlin::install_family(
        vm,
        e,
        owner,
        [
            "GenerateCellularNoise1D_Injected",
            "GenerateCellularNoise2D_Injected",
            "GenerateCellularNoise3D_Injected",
            "GenerateCellularCurlNoise2D_Injected",
            "GenerateCellularCurlNoise3D_Injected",
        ],
        |x| {
            let [d, dx, _] = c2(x, 0.);
            [d, dx]
        },
        c2,
        c3,
    );
}

#[test]
#[ignore = "requires installed KKS 2019.4.9f1 VFXModule and CoreModule"]
fn installed_kks_2019_cellular_and_curl_noise() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    check_cellular("2019.4.9f1", &dir, super::RELEASED)
}

#[cfg(test)]
pub(super) fn check_cellular(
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
            "GenerateCellularNoise1D",
            one,
            "UnityEngine.Vector2",
            &[0.0847679451, -0.0602793172][..],
        ),
        (
            "GenerateCellularNoise2D",
            two.clone(),
            "UnityEngine.Vector3",
            &[0.0912973657, 0.141229942, 0.101870708][..],
        ),
        (
            "GenerateCellularNoise3D",
            three.clone(),
            "UnityEngine.Vector4",
            &[0.233020902, 0.00698558195, 0.241551906, 0.171557441][..],
        ),
        (
            "GenerateCellularCurlNoise2D",
            two,
            "UnityEngine.Vector2",
            &[0.101870708, -0.141229942][..],
        ),
        (
            "GenerateCellularCurlNoise3D",
            three,
            "UnityEngine.Vector3",
            &[0.455374211, 0.577496231, 0.188759878][..],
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
                    // Preserve the original f32 results to within one
                    // micro-unit across compiler/architecture differences.
                    assert!((r - v).abs() < 1.0e-6, "{method}: {r} != {v}");
                }
            }
        }
    }
    Ok(())
}
