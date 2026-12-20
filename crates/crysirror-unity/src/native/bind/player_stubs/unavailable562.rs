// SPDX-License-Identifier: MPL-2.0
//! Verified Android JNI absence in exact Unity Windows x64 Mono profiles.
//! These MethodDefs exist, but direct invocation of the original Player
//! raises System.MissingMethodException. PDB stubs can be present in the
//! PE without being registered. Do not classify them as working calls.
use crate::native::Engine;
use crysirror_dotnet::clr::Runtime;

const MVID_562: [u8; 16] = [
    0x11, 0x44, 0x85, 0xe5, 0xf0, 0x3c, 0x04, 0x4d, 0x8d, 0xa5, 0x31, 0x80, 0xf0, 0x32, 0x97, 0xfe,
];
const MVID_567: [u8; 16] = [
    0x22, 0x46, 0xf9, 0x70, 0xee, 0xf0, 0xe4, 0x40, 0xba, 0x11, 0xdc, 0x12, 0x8c, 0x0b, 0xe4, 0xa6,
];
const MVID_181: [u8; 16] = [0x1d, 0xd2, 0x4f, 0xb4, 0x27, 0x6d, 0x0e, 0x42, 0xbf, 0x31, 0x8f, 0xe5, 0x5a, 0xef, 0x09, 0x78];

// These specific profiles have the same absent MethodDef tokens in different modules.
pub(super) const TOKENS: [u32; 146] = [
    0x06000028, 0x06000029, 0x06000034, 0x06000041, 0x06000042, 0x06000043, 0x06000045, 0x06000047,
    0x06000049, 0x0600004b, 0x0600004d, 0x0600004f, 0x06000050, 0x06000051, 0x06000052, 0x06000054,
    0x06000055, 0x06000056, 0x06000057, 0x06000058, 0x0600005a, 0x0600005c, 0x0600005d, 0x0600005f,
    0x06000060, 0x06000061, 0x06000062, 0x06000064, 0x06000066, 0x06000068, 0x06000069, 0x0600006b,
    0x0600006d, 0x0600006f, 0x06000071, 0x06000073, 0x06000074, 0x06000075, 0x06000076, 0x06000078,
    0x06000079, 0x0600007a, 0x0600007b, 0x0600007c, 0x0600007d, 0x0600007e, 0x0600007f, 0x06000080,
    0x06000081, 0x06000082, 0x06000084, 0x06000085, 0x06000086, 0x06000087, 0x06000088, 0x06000089,
    0x0600008a, 0x0600008b, 0x0600008c, 0x0600008d, 0x0600008e, 0x0600008f, 0x06000090, 0x06000091,
    0x06000092, 0x06000093, 0x06000094, 0x06000095, 0x06000096, 0x06000097, 0x06000099, 0x0600009a,
    0x0600009b, 0x0600009c, 0x0600009d, 0x0600009e, 0x0600009f, 0x060000a0, 0x060000a1, 0x060000a2,
    0x060000a3, 0x060000a5, 0x060000a6, 0x060000a7, 0x060000a8, 0x060000a9, 0x060000aa, 0x060000ab,
    0x060000ac, 0x060000ad, 0x060000ae, 0x060000af, 0x060000b0, 0x060000b1, 0x060000b2, 0x060000b3,
    0x060000b4, 0x060000b5, 0x060000b6, 0x060000b7, 0x060000b9, 0x060000bb, 0x060000bd, 0x060000bf,
    0x060000c1, 0x060000c3, 0x060000c5, 0x060000c7, 0x060000c9, 0x060000cb, 0x060000cc, 0x060000cd,
    0x060000ce, 0x060000cf, 0x060000d0, 0x060000d1, 0x060000d2, 0x060000d3, 0x060000d4, 0x060000d6,
    0x060000d8, 0x060000da, 0x060000dc, 0x060000de, 0x060000e0, 0x060000e2, 0x060000e4, 0x060000e6,
    0x060000e7, 0x060000e8, 0x060000e9, 0x060000ea, 0x060000eb, 0x060000ec, 0x060000ed, 0x060000ee,
    0x060000f0, 0x060000f1, 0x060000f2, 0x060000f3, 0x060000f4, 0x060000f5, 0x060000f6, 0x060000f7,
    0x060000f8, 0x060000f9,
];

pub(super) fn in_profile(e: &Engine, name: &str, mvid: [u8; 16]) -> bool {
    e.build_target == Some(19)
        && match e.unity_version.as_str() {
            "5.6.2f1" => name == "UnityEngine.dll" && mvid == MVID_562,
            "5.6.7f1" => name == "UnityEngine.dll" && mvid == MVID_567,
            "2018.1.9f2" => name == "UnityEngine.CoreModule.dll" && mvid == MVID_181,
            _ => false,
        }
}

pub(super) fn keys(vm: &Runtime, e: &Engine) -> Vec<(String, String, u8, bool)> {
    if e.build_target != Some(19) || !matches!(e.unity_version.as_str(), "5.6.2f1" | "5.6.7f1" | "2018.1.9f2") {
        return Vec::new();
    }
    let Some((_, asm)) = vm
        .assemblies()
        .find(|(_, asm)| in_profile(e, &asm.module_name, asm.module_version_id))
    else {
        return Vec::new();
    };
    let mut found = Vec::with_capacity(TOKENS.len());
    for (idx, owner) in asm.types.iter().enumerate() {
        for &token in &owner.methods {
            if TOKENS.binary_search(&token).is_err() {
                continue;
            }
            if let (Ok(ty), Ok(method)) =
                (asm.type_name(0x0200_0001 + idx as u32), asm.method(token))
            {
                let sig = &method.signature;
                if method.impl_flags & 0x1000 != 0 {
                    if let Ok(arity) = u8::try_from(sig.params.len()) {
                        found.push((ty, method.name.clone(), arity, !sig.has_this));
                    }
                }
            }
        }
    }
    found
}
