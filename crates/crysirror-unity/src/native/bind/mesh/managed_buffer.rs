// SPDX-License-Identifier: MPL-2.0
//! Owned guest Span<byte> exchange, shared by procedural Mesh vertices
//! and indices. The unowned native address space is never an asset source.
use crate::native::{
    Engine, R,
    bind::{extras::get_field, managed_utf16},
    host,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value};

/// Verify the module that declares the original Mesh vertex span type.
/// The last two tested profiles moved it to an exact companion module.
pub(super) fn declared_vertex_span_module(
    vm: &Runtime,
    e: &Engine,
    asm: usize,
    span: &TypeHandle,
) -> bool {
    let expected = match e.unity_version.as_str() {
        "6000.6.12f1" => Some([
            0xa5, 0x7f, 0xf3, 0x59, 0x42, 0xf4, 0x88, 0x47, 0x8a, 0x4b, 0xf7, 0xdb, 0x45, 0x50,
            0x3e, 0x58,
        ]),
        "6000.7.0f1" => Some([
            0x95, 0xa2, 0x45, 0x90, 0xc7, 0x41, 0x5c, 0x4c, 0x8a, 0x5f, 0x42, 0x5e, 0xf4, 0x06,
            0xb0, 0x1b,
        ]),
        _ => None,
    };
    if let Some(expected) = expected {
        vm.assembly(span.assembly).is_ok_and(|a| {
            a.name == "UnityEngine.ScriptingModule" && a.module_version_id == expected
        })
    } else {
        span.assembly == asm
    }
}

pub(super) fn read<T, const WIDTH: usize>(
    vm: &mut Runtime,
    source: &Value,
    span: &TypeHandle,
    declared: Option<usize>,
    start: usize,
    count: usize,
    decode: impl Fn([u8; WIDTH]) -> R<T>,
) -> R<Vec<T>> {
    if WIDTH == 0 || WIDTH > 4096 {
        return Err(host("unsupported managed Mesh element width"));
    }
    let parsed = managed_utf16::typed_referenced_value(vm, source, span)?;
    let begin = get_field(vm, &parsed, "begin")?.as_native_int()? as usize;
    let bytes = usize::try_from(get_field(vm, &parsed, "length")?.as_i32()?)
        .map_err(|_| host("negative mesh byte span length"))?;
    let units = bytes / WIDTH;
    if bytes % WIDTH != 0
        || units > crate::MAX_OBJECTS
        || declared.is_some_and(|n| n != units)
        || start.checked_add(count).is_none_or(|end| end > units)
    {
        return Err(host("invalid mesh byte span element extent"));
    }
    if bytes != 0 {
        vm.check_owned_guest_range(begin, bytes)?;
    }
    let mut out = Vec::with_capacity(count);
    let unit_block = 4096 / WIDTH;
    if count != 0 {
        let address = start
            .checked_mul(WIDTH)
            .and_then(|n| begin.checked_add(n))
            .ok_or_else(|| host("mesh span offset overflow"))?;
        for i in (0..count).step_by(unit_block) {
            let at = i
                .checked_mul(WIDTH)
                .and_then(|n| address.checked_add(n))
                .ok_or_else(|| host("mesh span block offset overflow"))?;
            let block = vm.read_native(at, (count - i).min(unit_block) * WIDTH)?;
            for row in block.chunks_exact(WIDTH) {
                out.push(decode(
                    row.try_into()
                        .map_err(|_| host("mesh span element width"))?,
                )?);
            }
        }
    }
    Ok(out)
}
