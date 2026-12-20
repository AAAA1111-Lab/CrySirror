// SPDX-License-Identifier: MPL-2.0
//! Strict Unity string span ingress. Original wrappers distinguish a null
//! string (0:0) from an explicitly empty one (1:0). A native address is
//! never dereferenced: only VM-owned guest storage is readable.
use crate::native::{R, bind::extras::get_field, host};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig};

pub(super) const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper";

pub(crate) fn parameter(
    vm: &mut Runtime,
    assembly: usize,
    sig: &TypeSig,
) -> Option<(TypeSig, TypeHandle)> {
    let TypeSig::ByRef(span_sig) = sig else {
        return None;
    };
    if !matches!(**span_sig, TypeSig::ValueType(_)) {
        return None;
    }
    let span = vm.signature_type(assembly, span_sig, &[], &[]).ok()?;
    if vm.type_name(&span).ok()?.as_str() != SPAN
        || !matches!(
            vm.assembly(span.assembly).ok()?.name.as_str(),
            "UnityEngine.CoreModule" | "UnityEngine.ScriptingModule"
        )
    {
        return None;
    }
    Some((sig.clone(), span))
}

pub(crate) fn typed_referenced_value(vm: &Runtime, arg: &Value, ty: &TypeHandle) -> R<Value> {
    let Value::ByRef(r) = arg else {
        return Err(host("expected a typed managed ByRef"));
    };
    match vm.read_byref(r)? {
        Value::Struct(s) if &s.ty == ty => Ok(Value::Struct(s)),
        _ => Err(host("unexpected managed ByRef type")),
    }
}

pub(crate) fn read(
    vm: &mut Runtime,
    arg: &Value,
    span: &TypeHandle,
    max_units: usize,
) -> R<Option<String>> {
    let arg = typed_referenced_value(vm, arg, span)?;
    let begin = get_field(vm, &arg, "begin")?.as_native_int()? as usize;
    let units = usize::try_from(get_field(vm, &arg, "length")?.as_i32()?)
        .map_err(|_| host("negative UTF-16 span length"))?;
    if units == 0 {
        return match begin {
            0 => Ok(None),
            1 => Ok(Some(String::new())),
            _ => Err(host("invalid empty UTF-16 span")),
        };
    }
    if units > max_units {
        return Err(host("UTF-16 span exceeds string budget"));
    }
    let bytes = units
        .checked_mul(2)
        .ok_or_else(|| host("UTF-16 span length overflow"))?;
    vm.check_owned_guest_range(begin, bytes)?;
    let bytes = vm.read_native(begin, bytes)?;
    let chars = bytes
        .chunks_exact(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .collect::<Vec<_>>();
    Ok(Some(
        String::from_utf16(&chars).map_err(|_| host("invalid UTF-16 span"))?,
    ))
}
