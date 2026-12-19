// SPDX-License-Identifier: MPL-2.0
//! Exact identities of the two original Linux Mono Player shutdown
//! dispatchers that broadcast even after a negative managed veto.
use crysirror_dotnet::clr::{Runtime, metadata::TypeSig};

fn shape(version: &str) -> Option<([u8; 16], u32, u32)> {
    Some(match version {
        "2023.2.22f1" => (
            [
                0x2c, 0xd7, 0xcd, 0xbc, 0xd4, 0x5d, 0x55, 0x4c, 0x9f, 0xdf, 0x1b, 0x1d, 0x0e, 0x9f,
                0xc0, 0xc5,
            ],
            0x0600_053a,
            0x0600_053c,
        ),
        "6000.0.85f2" => (
            [
                0x49, 0xc4, 0xc2, 0xaf, 0x44, 0xae, 0x1b, 0x43, 0x8f, 0x61, 0x50, 0x88, 0x47, 0xc6,
                0xc5, 0x87,
            ],
            0x0600_05dd,
            0x0600_05e1,
        ),
        _ => return None,
    })
}

pub(super) fn verified(vm: &Runtime, version: &str) -> bool {
    let Some((mvid, wants, commit)) = shape(version) else {
        return false;
    };
    let mut cores = vm
        .assemblies()
        .filter(|(_, a)| a.name == "UnityEngine.CoreModule");
    let Some((asm, a)) = cores.next() else {
        return false;
    };
    if cores.next().is_some() || a.module_version_id != mvid {
        return false;
    }
    let Ok(app) = vm.find_type(asm, "UnityEngine.Application") else {
        return false;
    };
    [
        ("Internal_ApplicationWantsToQuit", wants, TypeSig::Bool),
        ("Internal_ApplicationQuit", commit, TypeSig::Void),
    ]
    .into_iter()
    .all(|(name, token, ret)| {
        a.method(token).is_ok_and(|m| {
            m.name == name
                && m.owner == app.token
                && !m.signature.has_this
                && m.signature.generic_arity == 0
                && m.signature.params.is_empty()
                && m.signature.return_type == ret
                && m.body.is_some()
        })
    })
}

#[cfg(test)]
#[path = "quit_early_linux_tests.rs"]
mod tests;
