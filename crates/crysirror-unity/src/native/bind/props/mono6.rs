// SPDX-License-Identifier: MPL-2.0
//! Typed Unity Mono native receivers and original player profiles.
use crate::native::{Engine, R, host, world::{self, Kind}};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value};
pub(in crate::native::bind) use crate::native::bind::matches_static_icall as matches_call;

// Official Mono module MVIDs as little-endian metadata #GUID bytes.
const VERIFIED_LINUX_CORE_MVIDS: &[(&str, [u8; 16])] = &[
    (
        "2023.1.22f1",
        [
            0x02, 0x39, 0x15, 0x1b, 0x95, 0x96, 0xc0, 0x4f, 0xa1, 0xda, 0x65, 0x94, 0x0b, 0x8a,
            0x08, 0xc2,
        ],
    ),
    (
        "2023.2.22f1",
        [
            0x2c, 0xd7, 0xcd, 0xbc, 0xd4, 0x5d, 0x55, 0x4c, 0x9f, 0xdf, 0x1b, 0x1d, 0x0e, 0x9f,
            0xc0, 0xc5,
        ],
    ),
    (
        "6000.0.85f2",
        [
            0x49, 0xc4, 0xc2, 0xaf, 0x44, 0xae, 0x1b, 0x43, 0x8f, 0x61, 0x50, 0x88, 0x47, 0xc6,
            0xc5, 0x87,
        ],
    ),
    (
        "6000.1.17f1",
        [
            0x18, 0x4d, 0xb7, 0xc3, 0x40, 0x1c, 0xdf, 0x43, 0x91, 0xbf, 0xb5, 0xb9, 0xe2, 0xf6,
            0x29, 0xb1,
        ],
    ),
    (
        "6000.2.15f1",
        [
            0x7a, 0x02, 0xa1, 0x49, 0x07, 0x58, 0x31, 0x41, 0xb6, 0xb3, 0xab, 0x5a, 0x7f, 0xa4,
            0x79, 0x9b,
        ],
    ),
    (
        "6000.3.30f1",
        [
            0xb0, 0xa5, 0xea, 0xee, 0x46, 0xe1, 0x05, 0x47, 0xb4, 0xbb, 0x9c, 0x29, 0x32, 0xf8,
            0x7b, 0xb2,
        ],
    ),
    (
        "6000.4.12f1",
        [
            0xc2, 0x0a, 0x9d, 0xb7, 0x88, 0xe4, 0x7c, 0x4d, 0xbf, 0x03, 0xbb, 0xd7, 0x14, 0x44,
            0xaa, 0x06,
        ],
    ),
    (
        "6000.5.11f1",
        [
            0xee, 0xb8, 0xcf, 0x15, 0xfa, 0xd4, 0xc6, 0x4c, 0xa1, 0x38, 0x8a, 0xe9, 0xd7, 0xb0,
            0xca, 0xd7,
        ],
    ),
    (
        "6000.6.12f1",
        [
            0xf1, 0x1c, 0x7d, 0xee, 0x44, 0xb0, 0x12, 0x47, 0xa1, 0x40, 0x68, 0x7c, 0x0e, 0x23,
            0xdf, 0xb8,
        ],
    ),
    (
        "6000.7.0f1",
        [
            0xa7, 0x12, 0xcf, 0x13, 0x31, 0xaa, 0x84, 0x44, 0x88, 0xae, 0x69, 0xc8, 0x5f, 0xb3,
            0xe8, 0x11,
        ],
    ),
];

// These exact standalone Linux modules are used by the scoped Mesh and
// Renderer receivers. Do not broaden earlier verified property families.
pub(in crate::native::bind) fn verified_linux_core(e: &Engine, mvid: [u8; 16]) -> bool {
    e.build_target == Some(24) && VERIFIED_LINUX_CORE_MVIDS.contains(&(e.unity_version.as_str(), mvid))
}

pub(in crate::native::bind) fn pointer_abi_profile(version: &str, mvid: [u8; 16]) -> bool {
    version.starts_with("6000.") || VERIFIED_LINUX_CORE_MVIDS.contains(&(version, mvid))
}

pub(in crate::native::bind) fn valid_reference(
    vm: &mut Runtime,
    value: &Value,
    expected: Option<&TypeHandle>,
) -> R<bool> {
    let (Value::ByRef(slot), Some(ty)) = (value, expected) else {
        return Ok(false);
    };
    Ok(matches!(vm.read_byref(slot)?, Value::Struct(data) if &data.ty == ty))
}

/// Check the world identity, managed type, and cached guest ID of an asset argument.
pub(in crate::native::bind) fn asset_receiver(
    e: &Engine,
    vm: &mut Runtime,
    ty: &TypeHandle,
    class: i32,
    arg: &Value,
) -> R<Value> {
    let Value::NativeInt(raw) = arg else {
        return Err(host("Unity property: expected an IntPtr receiver"));
    };
    if *raw == 0 {
        return Err(world::null_reference());
    }
    let id = i32::try_from(*raw).map_err(|_| world::destroyed())?;
    let value = {
        let w = e.world()?;
        let o = w.obj(id)?;
        if o.class != class || &o.ty != ty || !matches!(o.kind, Kind::Asset(_)) {
            return Err(world::destroyed());
        }
        let value = Value::Object(o.wrapper.object());
        if w.try_id(&value) != Some(id) {
            return Err(world::destroyed());
        }
        value
    };
    if vm.runtime_type(&value)? != *ty || vm.get_field(value.as_object()?, "m_CachedPtr")? != *arg {
        return Err(world::destroyed());
    }
    Ok(value)
}
