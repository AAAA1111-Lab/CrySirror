// SPDX-License-Identifier: MPL-2.0
//! Scoped read-only counts on a native LightProbes asset. The separate
//! LightProbes.count/cellCount calls can inspect an aggregate scene manager;
//! do not alias those to this object's self counts.
use super::{LP, Shared, array, host, props};
use crate::native::bind::{matches_static_icall, props::mono6::{asset_receiver, verified_linux_core}};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const CLASS: i32 = 258;
const COUNT: &str = "get_countSelf_Injected";
const CELLS: &str = "get_cellCountSelf_Injected";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let first = match e.unity_version.as_str() {
        "2023.2.22f1" => 0x0600_0cb7,
        "6000.0.85f2" => 0x0600_0d81,
        "6000.1.17f1" => 0x0600_0d74,
        "6000.2.15f1" => 0x0600_0da6,
        "6000.3.30f1" => 0x0600_0e30,
        "6000.4.12f1" => 0x0600_10d2,
        "6000.5.11f1" => 0x0600_0e61,
        "6000.6.12f1" => 0x0600_0e90,
        "6000.7.0f1" => 0x0600_0dd2,
        _ => return,
    };
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let Ok(owner) = vm.find_type(asm, LP) else {
        return;
    };
    for (name, token, source) in [
        (COUNT, first, "m_Data.m_Positions"),
        (CELLS, first + 2, "m_Data.m_Tetrahedralization.m_Tetrahedra"),
    ] {
        let Ok(def) = vm
            .find_method(asm, LP, name, 1)
            .and_then(|h| vm.assembly(asm)?.method(h.token))
        else {
            continue;
        };
        if def.token != token
            || def.owner != owner.token
            || !matches_static_icall(def, &[TypeSig::I], &TypeSig::I4)
            || vm.has_any_binding(LP, name, 1, true)
        {
            continue;
        }
        let (engine, ty) = (e.clone(), owner.clone());
        vm.bind(
            MethodKey::new(LP, name, &["System.IntPtr"], true),
            move |vm, values| {
                let [raw] = values else {
                    return Err(host("unexpected LightProbes self count ABI"));
                };
                let object = asset_receiver(&engine, vm, &ty, CLASS, raw)?;
                let id = engine.world()?.id(&object)?;
                let length =
                    props::with_fields(&engine, id, |fields, _| array(fields, source).len())?;
                Ok(Some(Value::I32(i32::try_from(length).map_err(|_| {
                    host("LightProbes count exceeds the managed Int32 return")
                })?)))
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_self_tests.rs"]
mod tests;
