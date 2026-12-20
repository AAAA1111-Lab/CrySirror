// SPDX-License-Identifier: MPL-2.0
//! KKS retail Voronoise at 2BA9B0: 25 weighted hash cells, with the original
//! polynomial sine and unnormalized smoothstep range. In the CPU entrypoint
//! the negative log operands can make ordinary inputs return NaN.
use super::{Runtime, Shared, f32_arg, on, retail_floor};
use crysirror_dotnet::clr::Value;

fn hash(angle: f32) -> f32 {
    let u = angle * 0.15915493667125702f32 - 0.25;
    let u = u - u.round_ties_even();
    let x = 0.25 - u.abs();
    let q = x * x;
    let r = q * q;
    let a = (-76.56861877441406f32 * q + 81.60182189941406f32) * r;
    let b = -41.34165954589844f32 * q + 6.283185005187988f32;
    let value = (((a + b) + r * r * 39.65703201293945f32) * x) * 43758.546875f32;
    value - retail_floor(value)
}
fn voro(x: f32, y: f32, f: f32, warp: f32, smooth: f32) -> f32 {
    let sharp = 1. - smooth;
    let expo = ((sharp.ln() * 4.).exp() * 63.) + 1.;
    let px = x * f;
    let py = y * f;
    let ix = retail_floor(px);
    let iy = retail_floor(py);
    let tx = px - ix;
    let ty = py - iy;
    let mut w = 0.;
    let mut c = 0.;
    for b in -2..=2 {
        for a in -2..=2 {
            let p = ix + a as f32;
            let q = iy + b as f32;
            let [hx, hy, hz] = [
                hash(p * 127.1 + q * 311.7),
                hash(p * 269.5 + q * 183.3),
                hash(p * 419.2 + q * 371.9),
            ];
            let dx = (a as f32 - tx) + hx * warp;
            let dy = (b as f32 - ty) + hy * warp;
            let d = (dx * dx + dy * dy).sqrt().clamp(0., 1.);
            let s = (d * 3.) * d - ((d + d) * d) * d;
            let base = 1. - s * 1.414f32;
            let weight = (base.ln() * expo).exp();
            w += weight;
            c += weight * hz;
        }
    }
    2. * (c / w) - 1.
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, owner: &str) {
    on(
        vm,
        e,
        owner,
        &["GenerateVoroNoise2D_Injected"],
        4,
        true,
        |e, vm, a| {
            let p = e.layouts.vec2(vm, &a[0])?;
            let f = f32_arg(&a[1])?;
            let warp = f32_arg(&a[2])?;
            let smooth = f32_arg(&a[3])?;
            Ok(Some(Value::F32(voro(p.x, p.y, f, warp, smooth))))
        },
    );
}

#[test]
#[ignore = "requires installed KKS 2019.4.9f1 VFXModule and CoreModule"]
fn installed_kks_2019_voro_retains_native_log_domain() -> anyhow::Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    check_voro("2019.4.9f1", &dir, super::RELEASED)
}

#[cfg(test)]
pub(super) fn check_voro(version: &str, dir: &std::path::Path, owner: &str) -> anyhow::Result<()> {
    let core = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(core.join("mscorlib.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let vfx = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.VFXModule.dll"))?)?;
    let e = crate::native::session::empty_engine(version, [640, 480]);
    crate::native::bind::install(&mut vm, &e);
    let p = e
        .layouts
        .make(&mut vm, "UnityEngine.Vector2", &[-0.875, 1.75])?;
    let v = vm
        .invoke_static(
            vfx,
            owner,
            "GenerateVoroNoise2D",
            &[p, Value::F32(0.5), Value::F32(0.65), Value::F32(0.25)],
        )?
        .unwrap();
    assert!(v.as_f32()?.is_nan());
    Ok(())
}
