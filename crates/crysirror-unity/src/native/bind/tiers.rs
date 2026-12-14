// SPDX-License-Identifier: MPL-2.0
//! GraphicsSettings class 30. Use the serialized D3D11 compiler defines,
//! the same platform chosen for DXBC translation, not the host OS.
use super::{auto, material, on};
use crate::native::loader;
use crate::{
    managed::{Fields, Value as F},
    native::{R, Shared, host, math::boolean},
};
use crysirror_dotnet::clr::{Runtime, Value};
const TYPE: &str = "UnityEngine.Rendering.GraphicsSettings";
fn define(f: &Fields, tier: i32, bit: i32) -> R<bool> {
    if !(0..3).contains(&tier) || bit < 0 {
        return Err(host("invalid GraphicsTier or shader define"));
    }
    let Some(settings) = f.array("m_ShaderDefinesPerShaderCompiler") else {
        return Ok(false);
    };
    let Some(record) = settings.iter().find_map(|s| match s {
        F::Struct(r) if r.int("shaderPlatform") == Some(4) => Some(r),
        _ => None,
    }) else {
        return Ok(false);
    };
    let Some(words) = record.get(&format!("defines_Tier{}", tier + 1)) else {
        return Ok(false);
    };
    let word = match words {
        F::Array(a) => a
            .get(bit as usize / 32)
            .and_then(|v| {
                if let F::Int(n) = v {
                    Some(*n as u32)
                } else {
                    None
                }
            })
            .unwrap_or(0),
        F::Bytes(b) => {
            return Ok(b
                .get(bit as usize / 8)
                .is_some_and(|n| n & (1 << (bit % 8)) != 0));
        }
        _ => return Err(host("unknown PlatformShaderDefines bitset")),
    };
    Ok(word & (1 << (bit % 32)) != 0)
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        TYPE,
        &["GetGraphicsSettings"],
        0,
        true,
        |e, vm, _| {
            let (f, file) = auto::static_fields(e, TYPE)?;
            if let Some(file) = file {
                let path = e.files()?.files[file]
                    .file
                    .objects
                    .iter()
                    .find(|o| o.class_id == 30)
                    .map(|o| o.path_id);
                if let Some(path_id) = path {
                    return loader::load_pptr(
                        e,
                        vm,
                        file,
                        crate::PPtr {
                            file_id: 0,
                            path_id,
                        },
                    )
                    .map(Some);
                }
            }
            let live = {
                let w = e.world()?;
                w.order
                    .iter()
                    .copied()
                    .find(|i| w.objects.get(i).is_some_and(|o| o.class == 30))
            };
            if let Some(id) = live {
                return e.world()?.wrapper(id).map(Some);
            }
            let ty = e.managed_type(vm, TYPE)?;
            let obj = vm.new_object(&ty)?;
            material::new_asset(e, vm, obj, 30, "GraphicsSettings", f)?;
            Ok(Some(Value::Object(obj)))
        },
    );
    on(vm, e, TYPE, &["HasShaderDefine"], 2, true, |e, _, a| {
        let (f, _) = auto::static_fields(e, TYPE)?;
        Ok(boolean(define(&f, a[0].as_i32()?, a[1].as_i32()?)?))
    });
    on(
        vm,
        e,
        "UnityEngine.Graphics",
        &["get_activeTier"],
        0,
        true,
        |e, _, _| Ok(Some(Value::I32(e.settings()?.graphics_tier))),
    );
    on(
        vm,
        e,
        "UnityEngine.Graphics",
        &["set_activeTier"],
        1,
        true,
        |e, _, a| {
            let tier = a[0].as_i32()?;
            if !(0..3).contains(&tier) {
                return Err(host("invalid GraphicsTier"));
            }
            e.settings()?.graphics_tier = tier;
            Ok(None)
        },
    );
}
#[test]
fn tier_and_compiler_bitsets() -> anyhow::Result<()> {
    let entry = |platform, words| {
        F::Struct(Fields(vec![
            ("shaderPlatform".into(), F::Int(platform)),
            ("defines_Tier1".into(), F::Array(words)),
            ("defines_Tier3".into(), F::Array(vec![F::Int(1 << 21)])),
        ]))
    };
    let f = Fields(vec![(
        "m_ShaderDefinesPerShaderCompiler".into(),
        F::Array(vec![
            entry(3, vec![F::Int(-1)]),
            entry(4, vec![F::Int(2), F::Int(4)]),
        ]),
    )]);
    assert!(define(&f, 0, 1)?);
    assert!(define(&f, 0, 34)?);
    assert!(!define(&f, 0, 21)?);
    assert!(define(&f, 2, 21)?);
    assert!(define(&f, 3, 1).is_err());
    Ok(())
}
