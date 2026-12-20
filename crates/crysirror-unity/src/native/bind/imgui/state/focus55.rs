// SPDX-License-Identifier: MPL-2.0
//! Exact Unity 5.5.6f1 Win64 Mono GUIUtility focus ABI. The original
//! GrabMouseControl is an alias for Internal_SetHotControl. It only
//! changes the signed IMGUI control ID in the active GUI state.
use super::{Engine, Shared, gui};
use crate::native::math::boolean;
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.GUIUtility";
const WIN64_MVID: [u8; 16] = [
    0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23, 0xd8, 0x09,
];

type Slot = (u32, &'static str, &'static [TypeSig], TypeSig);
const GET_HOT: Slot = (0x06002708, "Internal_GetHotControl", &[], TypeSig::I4);
const SET_HOT: Slot = (
    0x06002709,
    "Internal_SetHotControl",
    &[TypeSig::I4],
    TypeSig::Void,
);
const GRAB: Slot = (
    0x0600270b,
    "GrabMouseControl",
    &[TypeSig::I4],
    TypeSig::Void,
);
const RELEASE: Slot = (0x0600270c, "ReleaseMouseControl", &[], TypeSig::Void);
const HAS: Slot = (0x0600270d, "HasMouseControl", &[TypeSig::I4], TypeSig::Bool);
const GET_KEY: Slot = (0x06002710, "get_keyboardControl", &[], TypeSig::I4);
const SET_KEY: Slot = (
    0x06002711,
    "set_keyboardControl",
    &[TypeSig::I4],
    TypeSig::Void,
);
const BINDINGS: [Slot; 5] = [GRAB, RELEASE, HAS, GET_KEY, SET_KEY];

fn verified(vm: &Runtime, e: &Engine) -> bool {
    if e.unity_version != "5.5.6f1" || e.build_target != Some(19) {
        return false;
    }
    let Some((asm, module)) = vm
        .assemblies()
        .find(|(_, module)| module.name == "UnityEngine" && module.module_version_id == WIN64_MVID)
    else {
        return false;
    };
    let Ok(owner) = vm.find_type(asm, OWNER) else {
        return false;
    };
    BINDINGS
        .iter()
        .chain([&GET_HOT, &SET_HOT])
        .all(|(token, name, params, result)| {
            module.method(*token).is_ok_and(|m| {
                m.name == *name
                    && m.owner == owner.token
                    && crate::native::bind::props::mono6::matches_call(m, params, result)
            })
        })
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !verified(vm, e) {
        return;
    }
    for (token, name, params, _) in BINDINGS {
        let args = if params.is_empty() {
            &[][..]
        } else {
            &["System.Int32"][..]
        };
        let e = e.clone();
        vm.bind(MethodKey::new(OWNER, name, args, true), move |_, a| {
            let mut state = gui(&e)?;
            match token {
                0x0600270b => state.hot = a[0].as_i32()?,
                0x0600270c => state.hot = 0,
                0x0600270d => return Ok(boolean(state.hot == a[0].as_i32()?)),
                0x06002710 => return Ok(Some(Value::I32(state.keyboard))),
                0x06002711 => state.keyboard = a[0].as_i32()?,
                _ => unreachable!("focus55 binding table"),
            }
            Ok(None)
        });
    }
}

#[cfg(test)]
#[path = "focus55_tests.rs"]
mod tests;
