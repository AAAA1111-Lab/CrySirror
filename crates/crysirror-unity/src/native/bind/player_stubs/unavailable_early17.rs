// SPDX-License-Identifier: MPL-2.0
//! Exact Windows x64 Unity 2017.1–2017.3 original missing natives.
//! Native addresses/names remaining in the .1/.2 PE do not constitute
//! registration: original legacy Mono and MonoBleedingEdge both raise
//! MissingMethodException for every JNI icall in these two profiles.
use crate::native::Engine;
use crysirror_dotnet::clr::Runtime;

struct Profile {
    version: &'static str,
    module: &'static str,
    mvid: [u8; 16],
    css: &'static [u32],
}

const V171: Profile = Profile {
    version: "2017.1.5f1",
    module: "UnityEngine.dll",
    mvid: [
        0xa6, 0xd0, 0x74, 0x2a, 0x1b, 0x18, 0x08, 0x4b, 0x9d, 0xcc, 0x36, 0xd9, 0x0f, 0xb1, 0x45,
        0x3c,
    ],
    css: &[
        0x06003ce8, 0x06003ce9, 0x06003ceb, 0x06003ced, 0x06003cee, 0x06003cef, 0x06003cf0,
        0x06003cf1, 0x06003cf2, 0x06003cf3, 0x06003cf4, 0x06003cf5, 0x06003cf6, 0x06003cf7,
        0x06003cf8, 0x06003cf9, 0x06003cfa, 0x06003cfb, 0x06003cfc, 0x06003d00, 0x06003d01,
        0x06003d02, 0x06003d03, 0x06003d04, 0x06003d05, 0x06003d06, 0x06003d07, 0x06003d08,
        0x06003d09, 0x06003d0a, 0x06003d0b, 0x06003d0c, 0x06003d0d, 0x06003d0e, 0x06003d0f,
        0x06003d10, 0x06003d11, 0x06003d12, 0x06003d13, 0x06003d14, 0x06003d15, 0x06003d16,
        0x06003d17, 0x06003d18, 0x06003d19, 0x06003d1a, 0x06003d1b, 0x06003d1c, 0x06003d1d,
        0x06003d1e, 0x06003d1f, 0x06003d20, 0x06003d21, 0x06003d22, 0x06003d23, 0x06003d24,
        0x06003d25, 0x06003d26, 0x06003d27, 0x06003d28, 0x06003d29, 0x06003d2a, 0x06003d2b,
        0x06003d2c, 0x06003d2d, 0x06003d2e, 0x06003d2f, 0x06003d30, 0x06003d31, 0x06003d32,
        0x06003d33, 0x06003d34, 0x06003d35, 0x06003d36, 0x06003d37,
    ],
};

const V172: Profile = Profile {
    version: "2017.2.5f1",
    module: "UnityEngine.CoreModule.dll",
    mvid: [
        0xd2, 0xef, 0xbb, 0x21, 0xf2, 0xbc, 0x36, 0x4f, 0x89, 0x8b, 0x34, 0x07, 0x46, 0x58, 0x6b,
        0x64,
    ],
    css: &[
        0x06001ac4, 0x06001ac5, 0x06001ac7, 0x06001ac9, 0x06001aca, 0x06001acb, 0x06001acc,
        0x06001acd, 0x06001ace, 0x06001acf, 0x06001ad0, 0x06001ad1, 0x06001ad2, 0x06001ad3,
        0x06001ad4, 0x06001ad5, 0x06001ad6, 0x06001ad7, 0x06001ad8, 0x06001adc, 0x06001add,
        0x06001ade, 0x06001adf, 0x06001ae0, 0x06001ae1, 0x06001ae2, 0x06001ae3, 0x06001ae4,
        0x06001ae5, 0x06001ae6, 0x06001ae7, 0x06001ae8, 0x06001ae9, 0x06001aea, 0x06001aeb,
        0x06001aec, 0x06001aed, 0x06001aee, 0x06001aef, 0x06001af0, 0x06001af1, 0x06001af2,
        0x06001af3, 0x06001af4, 0x06001af5, 0x06001af6, 0x06001af7, 0x06001af8, 0x06001af9,
        0x06001afa, 0x06001afb, 0x06001afc, 0x06001afd, 0x06001afe, 0x06001aff, 0x06001b00,
        0x06001b01, 0x06001b02, 0x06001b03, 0x06001b04, 0x06001b05, 0x06001b06, 0x06001b07,
        0x06001b08, 0x06001b09, 0x06001b0a, 0x06001b0b, 0x06001b0c, 0x06001b0d, 0x06001b0e,
        0x06001b0f, 0x06001b10, 0x06001b11, 0x06001b12, 0x06001b13,
    ],
};

const V173: Profile = Profile {
    version: "2017.3.1f1",
    module: "UnityEngine.CoreModule.dll",
    mvid: [
        0x9e, 0x93, 0x58, 0x4b, 0x7a, 0x89, 0x34, 0x4c, 0x94, 0x2e, 0xfe, 0x34, 0x4a, 0xe2, 0x50,
        0xa9,
    ],
    css: &[
        0x060003d0, 0x060003d1, 0x06001b3c, 0x06001b3d, 0x06001b3f, 0x06001b41, 0x06001b42,
        0x06001b43, 0x06001b44, 0x06001b45, 0x06001b46, 0x06001b47, 0x06001b48, 0x06001b49,
        0x06001b4a, 0x06001b4b, 0x06001b4c, 0x06001b4d, 0x06001b4e, 0x06001b4f, 0x06001b50,
        0x06001b54, 0x06001b55, 0x06001b56, 0x06001b57, 0x06001b58, 0x06001b59, 0x06001b5a,
        0x06001b5b, 0x06001b5c, 0x06001b5d, 0x06001b5e, 0x06001b5f, 0x06001b60, 0x06001b61,
        0x06001b62, 0x06001b63, 0x06001b64, 0x06001b65, 0x06001b66, 0x06001b67, 0x06001b68,
        0x06001b69, 0x06001b6a, 0x06001b6b, 0x06001b6c, 0x06001b6d, 0x06001b6e, 0x06001b6f,
        0x06001b70, 0x06001b71, 0x06001b72, 0x06001b73, 0x06001b74, 0x06001b75, 0x06001b76,
        0x06001b77, 0x06001b78, 0x06001b79, 0x06001b7a, 0x06001b7b, 0x06001b7c, 0x06001b7d,
        0x06001b7e, 0x06001b7f, 0x06001b80, 0x06001b81, 0x06001b82, 0x06001b83, 0x06001b84,
        0x06001b85, 0x06001b86, 0x06001b87, 0x06001b88, 0x06001b89, 0x06001b8a, 0x06001b8b,
    ],
};

fn profile(e: &Engine) -> Option<&'static Profile> {
    if e.build_target != Some(19) {
        return None;
    }
    [&V171, &V172, &V173]
        .into_iter()
        .find(|profile| profile.version == e.unity_version)
}

impl Profile {
    fn matches_module(&self, module: &str, mvid: [u8; 16]) -> bool {
        module == self.module && mvid == self.mvid
    }
    fn matches_token(&self, token: u32) -> bool {
        self.css.binary_search(&token).is_ok()
            || super::unavailable562::TOKENS.binary_search(&token).is_ok()
    }
}

pub(super) fn contains(e: &Engine, module: &str, mvid: [u8; 16], token: u32) -> bool {
    profile(e).is_some_and(|p| p.matches_module(module, mvid) && p.matches_token(token))
}

pub(super) fn install(vm: &mut Runtime, e: &Engine) {
    let Some(p) = profile(e) else { return };
    let Some((_, asm)) = vm
        .assemblies()
        .find(|(_, asm)| p.matches_module(&asm.module_name, asm.module_version_id))
    else {
        return;
    };
    let mut keys = Vec::new();
    for (idx, owner) in asm.types.iter().enumerate() {
        for &token in &owner.methods {
            if !p.matches_token(token) {
                continue;
            }
            let (Ok(ty), Ok(method)) = (asm.type_name(0x0200_0001 + idx as u32), asm.method(token))
            else {
                return;
            };
            if !method.signature.has_this
                && method.impl_flags & 0x1000 != 0
                && method.body.is_none()
            {
                keys.push((ty, method.name.clone(), method.signature.params.len()));
            }
        }
    }
    let expected = p.css.len() + super::unavailable562::TOKENS.len();
    if keys.len() != expected {
        return;
    }
    for (owner, name, arity) in keys {
        vm.bind_named(&owner, &name, arity, true, |_, _| {
            Err(super::retail_unavailable())
        });
    }
}
