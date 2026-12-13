// SPDX-License-Identifier: MPL-2.0
//! Both char* constructors use CLR-tracked regions. No host pointer dereference.
use super::*;

pub(super) fn read(vm: &mut Runtime, e: &ExternalMethod, args: &[Value]) -> VmResult<Vec<u16>> {
    let sig = &e.signature;
    if e.owner != TypeHandle::builtin(14)
        || !sig.has_this
        || sig.explicit_this
        || sig.calling_convention != 0
        || sig.generic_arity != 0
        || sig.sentinel.is_some()
        || !e.method_args.is_empty()
        || sig.return_type != TypeSig::Void
        || args.len() != 1 + sig.params.len()
        || !matches!(sig.params.as_slice(),[TypeSig::Ptr(t)] | [TypeSig::Ptr(t),TypeSig::I4,TypeSig::I4] if **t==TypeSig::Char)
    {
        return Err(unsupported(e));
    }
    vm.validate_intrinsic_modifiers(e)?;
    let obj = args[0].as_object()?;
    let base = args[1].as_native_int()? as usize;
    let bytes = if args.len() == 4 {
        let start = args[2].as_i32()?;
        let len = args[3].as_i32()?;
        if len < 0 || start < 0 {
            return Err(vm.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                if len < 0 { "length" } else { "startIndex" },
            ));
        }
        if len == 0 {
            return Ok(Vec::new());
        }
        if base == 0 {
            return Err(vm.completion_parameter_error("System.ArgumentNullException", "value"));
        }
        let offset = (start as usize)
            .checked_mul(2)
            .ok_or_else(|| invalid("string pointer offset overflow"))?;
        let count = (len as usize)
            .checked_mul(2)
            .ok_or_else(|| invalid("string pointer length overflow"))?;
        let extent = offset
            .checked_add(count)
            .ok_or_else(|| invalid("string pointer range overflow"))?;
        vm.native_memory_validate(base, extent)?;
        vm.heap.check_string_replacement(obj, len as usize)?;
        vm.native_memory_read(
            base.checked_add(offset)
                .ok_or_else(|| invalid("string pointer overflow"))?,
            count,
        )?
    } else {
        if base == 0 {
            return Ok(Vec::new());
        }
        let max = vm
            .heap
            .resource_limits()
            .max_string_code_units
            .map(|n| n.saturating_mul(2));
        vm.native_terminated_memory(base, 2, max)?
    };
    let n = bytes.len() / 2;
    vm.heap.check_string_replacement(obj, n)?;
    vm.steps = vm
        .steps
        .checked_add(n as u64)
        .ok_or_else(|| Error::ResourceLimit("string constructor work overflow".into()))?;
    if vm.config.max_steps.is_some_and(|max| vm.steps > max) {
        return Err(Error::ResourceLimit("string constructor execution budget".into()).into());
    }
    let mut out = Vec::new();
    out.try_reserve_exact(n)
        .map_err(|_| managed("System.OutOfMemoryException", "string constructor buffer"))?;
    out.extend(
        bytes
            .chunks_exact(2)
            .map(|b| u16::from_ne_bytes([b[0], b[1]])),
    );
    Ok(out)
}
