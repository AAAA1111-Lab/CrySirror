// SPDX-License-Identifier: MPL-2.0
//! Buffer and kernel calls which 2020.1 and later added. A buffer's native
//! pointer doubles as its `GraphicsBufferHandle`.
use super::*;

/// `GraphicsBuffer.Target` Append and Counter, and `ComputeBufferType`
/// Append and Counter: the kinds with a hidden counter.
const TARGET_COUNTED: i32 = 64 | 128;
const TYPE_COUNTED: i32 = 1 | 2;

pub(in crate::native::bind) fn handle(e: &Engine, vm: &mut Runtime, p: isize) -> R<Value> {
    let id = u32::try_from(p).map_err(|_| host("graphics buffer handle"))?;
    crate::native::bind::physics::named(e, vm, "UnityEngine.GraphicsBufferHandle", &[("value", Value::I32(id as i32))])
}

fn owned(e: &Engine, vm: &mut Runtime, this: &Value, f: impl Fn(&Buffer) -> i32) -> R<Option<Value>> {
    Ok(Some(Value::I32(f(&lookup(e, vm, this)?))))
}

/// CPU writes go straight to the storage a shader would read.
fn begin_write(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    let b = lookup(e, vm, &a[0])?;
    let at = range(b, index(&a[1])?, index(&a[2])?)?;
    Ok(Some(Value::NativeInt(at as isize)))
}

fn copy_whole(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    let (from, to) = (lookup(e, vm, &a[0])?, lookup(e, vm, &a[1])?);
    let size = from.count * from.stride;
    if size != to.count * to.stride {
        return Err(host("Graphics.CopyBuffer needs buffers of the same size"));
    }
    vm.move_guest_memory(to.base, from.base, size)?;
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, GB, &["InitBuffer"], 4, true, |e, vm, a| {
        let p = new_buffer(e, vm, a[2].as_i32()?, a[3].as_i32()?, a[0].as_i32()?)?;
        if let Some(b) = buffers(e)?.get_mut(&p) {
            b.usage = a[1].as_i32()?;
        }
        Ok(Some(Value::NativeInt(p)))
    });
    on(vm, e, GB, &["InternalGetData"], 5, false, |e, vm, a| transfer(e, vm, a, false));
    on(vm, e, GB, &["get_target"], 0, false, |e, vm, a| owned(e, vm, &a[0], |b| b.kind));
    on(vm, e, GB, &["GetUsageFlags"], 0, false, |e, vm, a| owned(e, vm, &a[0], |b| b.usage));
    // ComputeBufferMode.Immutable; SubUpdates only selects the write path.
    on(vm, e, CB, &["get_usage"], 0, false, |e, vm, a| owned(e, vm, &a[0], |b| b.usage));
    on(vm, e, GB, &["SetName"], 1, false, |_, _, _| Ok(None));
    on(vm, e, GB, &["SetCounterValue"], 1, false, |e, vm, a| {
        let p = ptr(vm, &a[0])?;
        let value = a[1].as_i32()? as u32;
        buffers(e)?.get_mut(&p).ok_or_else(|| host("released buffer handle"))?.counter = value;
        Ok(None)
    });
    on(vm, e, GB, &["get_bufferHandle_Injected"], 1, false, |e, vm, a| {
        let p = ptr(vm, &a[0])?;
        let v = handle(e, vm, p)?;
        put(vm, &a[1], v)?;
        Ok(None)
    });
    for owner in [CB, GB] {
        on(vm, e, owner, &["IsValidBuffer"], 1, true, |e, vm, a| {
            Ok(Some(Value::I32(i32::from(!a[0].is_null() && binding_id(e, vm, &a[0])? != 0))))
        });
        on(vm, e, owner, &["BeginBufferWrite"], 2, false, begin_write);
        on(vm, e, owner, &["EndBufferWrite"], 1, false, |_, _, _| Ok(None));
    }
    // C is a ComputeBuffer operand, G a GraphicsBuffer.
    for (name, compute) in [("CopyCountCC", true), ("CopyCountCG", true), ("CopyCountGC", false), ("CopyCountGG", false)] {
        on(vm, e, GB, &[name], 3, true, move |e, vm, a| {
            let (from, to) = (lookup(e, vm, &a[0])?, lookup(e, vm, &a[1])?);
            let mask = if compute { TYPE_COUNTED } else { TARGET_COUNTED };
            let counter = if from.kind & mask != 0 { from.counter } else { 0 };
            vm.write_native(range(to, index(&a[2])?, 4)?, &counter.to_le_bytes())?;
            Ok(None)
        });
    }
    on(vm, e, "UnityEngine.Graphics", &["CopyBufferImpl"], 2, true, copy_whole);
    for name in ["Internal_SetBuffer", "Internal_SetGraphicsBuffer"] {
        on(vm, e, CS, &[name], 3, false, |e, vm, a| {
            let id = binding_id(e, vm, &a[3])?;
            param(e, &a[0], format!("{}.{}", a[1].as_i32()?, a[2].as_i32()?), managed::Value::Int(id as i64))?;
            Ok(None)
        });
    }
    for name in ["SetConstantBuffer", "SetConstantComputeBuffer", "SetConstantGraphicsBuffer"] {
        on(vm, e, CS, &[name], 4, false, |e, vm, a| {
            let id = binding_id(e, vm, &a[2])?;
            param(e, &a[0], a[1].as_i32()?.to_string(), managed::Value::Int(id as i64))?;
            Ok(None)
        });
    }
    on(vm, e, CS, &["Internal_DispatchIndirectGraphicsBuffer"], 3, false, |e, _, a| dispatch(e, &a[0], a[1].as_i32()?));
}
