// SPDX-License-Identifier: MPL-2.0
//! ComputeBuffer and ComputeShader. Buffers keep their elements on the CPU
//! so SetData/GetData/CopyCount round-trip. Compute kernels are compiled
//! device programs (DXBC and similar) that this player does not execute:
//! `SystemInfo.supportsComputeShaders` reports false, kernel lookup and
//! parameters follow the asset, and Dispatch reports visibly once per shader.
use super::{on, props};
use crate::managed;
use crate::native::{Engine, R, Shared, gfx::BufferRange, host, math::{f32_arg, put}};
use crysirror_dotnet::clr::{Runtime, Value, value::{ManagedByRef, ObjectData}};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

const CB: &str = "UnityEngine.ComputeBuffer";
const GB: &str = "UnityEngine.GraphicsBuffer";
const CS: &str = "UnityEngine.ComputeShader";

pub(super) mod modern;

/// Storage belongs to the CLR domain and participates in its native
/// allocation limit. Handles in managed fields are never storage addresses.
#[derive(Clone, Copy)]
pub(crate) struct Buffer {
    count: usize,
    stride: usize,
    kind: i32,
    base: usize,
    counter: u32,
    /// `GraphicsBuffer.UsageFlags` or `ComputeBufferMode`.
    usage: i32,
}

fn buffers(e: &Engine) -> R<MutexGuard<'_, BTreeMap<isize, Buffer>>> {
    e.compute_buffers.lock().map_err(|_| host("ComputeBuffer lock"))
}

fn new_buffer(e: &Engine, vm: &mut Runtime, count: i32, stride: i32, kind: i32) -> R<isize> {
    static NEXT: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0x4342_0000);
    if count <= 0 || stride <= 0 || stride % 4 != 0 {
        return Err(host(format!("ComputeBuffer count {count} stride {stride} is invalid")));
    }
    let bytes = (count as usize).checked_mul(stride as usize)
        .filter(|n| *n <= i32::MAX as usize).ok_or_else(|| host("ComputeBuffer size overflow"))?;
    let mut table = buffers(e)?;
    let p = NEXT.fetch_add(16, std::sync::atomic::Ordering::Relaxed);
    let base = vm.allocate_domain_storage(bytes, 16)?;
    table.insert(p, Buffer { count: count as usize, stride: stride as usize, kind, base, counter: 0, usage: 0 });
    Ok(p)
}

fn index(a: &Value) -> R<usize> {
    usize::try_from(a.as_i32()?).map_err(|_| host("negative buffer range"))
}

fn range(b: Buffer, offset: usize, size: usize) -> R<usize> {
    if offset.checked_add(size).is_none_or(|n| n > b.count * b.stride) {
        return Err(host("buffer byte range exceeds allocation"));
    }
    Ok(b.base + offset)
}

fn lookup(e: &Engine, vm: &mut Runtime, value: &Value) -> R<Buffer> {
    let p = ptr(vm, value)?;
    buffers(e)?.get(&p).copied().ok_or_else(|| host("released buffer handle"))
}

pub(super) fn readback_range(e: &Engine, vm: &mut Runtime, value: &Value, slice: Option<(i32,i32)>) -> R<Option<(usize, usize)>> {
    let b = lookup(e, vm, value)?;
    let (size, offset) = slice.unwrap_or(((b.count * b.stride) as i32, 0));
    if size <= 0 || offset < 0 { return Ok(None); }
    Ok(range(b, offset as usize, size as usize).ok().map(|addr| (addr, size as usize)))
}

fn transfer(e: &Engine, vm: &mut Runtime, a: &[Value], upload: bool) -> R<Option<Value>> {
    let b = lookup(e, vm, &a[0])?;
    let array = a[1].as_object()?;
    let (len, ty) = match vm.heap.get(array)? {
        ObjectData::Array { elements, element_type, .. } => (elements.len(), element_type.clone()),
        _ => return Err(host("buffer transfer requires an array")),
    };
    let (managed, device, count, width) = (index(&a[2])?, index(&a[3])?, index(&a[4])?, index(&a[5])?);
    if managed.checked_add(count).is_none_or(|n| n > len) {
        return Err(host("buffer transfer exceeds managed array"));
    }
    let blank = vm.default_value(&ty)?;
    if width == 0 || vm.native_value_image(&ty, &blank)?.len() != width {
        return Err(host("buffer transfer element layout mismatch"));
    }
    let (offset, size) = transfer_range(device, count, width)?;
    let start = range(b, offset, size)?;
    for i in 0..count {
        let r = ManagedByRef::ArrayElement { array, index: managed + i };
        let at = start + i * width;
        if upload {
            let value = vm.read_byref(&r)?;
            vm.native_typed_write(at, &ty, &value)?;
        } else {
            let value = vm.native_typed_read(at, &ty)?;
            vm.write_byref(&r, value)?;
        }
    }
    Ok(None)
}

fn transfer_range(index: usize, count: usize, width: usize) -> R<(usize, usize)> {
    let bytes = |n: usize| n.checked_mul(width).ok_or_else(|| host("buffer transfer overflow"));
    Ok((bytes(index)?, bytes(count)?))
}

pub(super) fn binding_id(e: &Engine, vm: &mut Runtime, this: &Value) -> R<isize> {
    if this.is_null() {return Ok(0)}
    let id = vm.get_field(this.as_object()?, "m_Ptr")?.as_native_int()?;
    Ok(if buffers(e)?.contains_key(&id) { id } else { 0 })
}

/// (buffer, offset, size) operands of a constant buffer binding.
pub(super) fn constant_range(e: &Engine, vm: &mut Runtime, buffer: &Value, offset: &Value, size: &Value) -> R<BufferRange> {
    Ok(BufferRange { buffer: binding_id(e, vm, buffer)?, offset: index(offset)?, size: index(size)? })
}

/// The words of a bound range, or none once its buffer is released.
pub(crate) fn words(e: &Engine, vm: &mut Runtime, r: BufferRange) -> R<Option<Vec<u32>>> {
    let Some(b) = buffers(e)?.get(&r.buffer).copied() else { return Ok(None) };
    let rest = (b.count * b.stride).saturating_sub(r.offset);
    let size = if r.size == 0 { rest } else { rest.min(r.size) } & !3;
    if size == 0 {
        return Ok(None);
    }
    let bytes = vm.read_native(range(b, r.offset, size)?, size)?;
    Ok(Some(bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect()))
}

fn ptr(vm: &mut Runtime, this: &Value) -> R<isize> {
    match vm.get_field(this.as_object()?, "m_Ptr")? {
        Value::NativeInt(p) if p != 0 => Ok(p),
        _ => Err(host("ComputeBuffer has been released")),
    }
}

/// Kernel names of a ComputeShader asset across serialized layouts.
fn kernels(e: &Engine, id: i32) -> R<Vec<String>> {
    let (f, _) = props::component_fields(e, id)?;
    let mut names = Vec::new();
    fn walk(v: &managed::Value, out: &mut Vec<String>) {
        match v {
            managed::Value::Struct(s) => {
                for (n, c) in &s.0 {
                    if n == "kernels" || n == "m_Kernels" {
                        if let managed::Value::Array(items) = c {
                            for k in items {
                                if let managed::Value::Struct(k) = k
                                    && let Some(managed::Value::String(name)) = k.get("name").or_else(|| k.get("m_Name"))
                                    && !out.contains(name)
                                {
                                    out.push(name.clone());
                                }
                            }
                        }
                    } else {
                        walk(c, out);
                    }
                }
            }
            managed::Value::Array(items) => items.iter().for_each(|i| walk(i, out)),
            _ => {}
        }
    }
    walk(&managed::Value::Struct(f), &mut names);
    Ok(names)
}

/// Parameters are kept per shader for diagnostics and later reads.
fn param(e: &Engine, this: &Value, key: String, v: managed::Value) -> R<()> {
    let id = e.world()?.id(this)?;
    props::update_fields(e, id, |f| props::set_field(f, &format!("crysirror.param.{key}"), v))
}

fn dispatch(e: &Engine, this: &Value, kernel: i32) -> R<Option<Value>> {
    static REPORTED: std::sync::OnceLock<Mutex<BTreeSet<i32>>> = std::sync::OnceLock::new();
    let id = e.world()?.id(this)?;
    if REPORTED.get_or_init(Default::default).lock().map_err(|_| host("compute report lock"))?.insert(id) {
        let name = kernels(e, id)?.get(kernel.max(0) as usize).cloned().unwrap_or_default();
        let shader = e.world()?.obj(id)?.name.clone();
        e.warn(format!("ComputeShader {shader} kernel {name}: compute programs are not executed by this player"));
    }
    Ok(None)
}

pub(crate) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, "UnityEngine.Material", &["SetBuffer"], 2, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let name = crate::native::text(vm, &a[1])?;
        if a[2].is_null() {
            e.gfx()?.material_buffers.remove(&(id, name));
        } else {
            let p = ptr(vm, &a[2])?;
            if !buffers(e)?.contains_key(&p) {return Err(host("invalid ComputeBuffer"));}
            e.gfx()?.material_buffers.insert((id, name), p);
        }
        Ok(None)
    });
    // ---- ComputeBuffer ----
    on(vm, e, CB, &["InitBuffer"], 4, true, |e, vm, a| {
        if matches!(a[0], Value::Object(_)) {
            // 2017.4/2018.x: InitBuffer(buffer, count, stride, type) sets m_Ptr.
            let p = new_buffer(e, vm, a[1].as_i32()?, a[2].as_i32()?, a[3].as_i32()?)?;
            if let Err(err) = vm.set_field(a[0].as_object()?, "m_Ptr", Value::NativeInt(p)) {
                if let Some(b) = buffers(e)?.remove(&p) { vm.release_domain_storage(b.base)?; }
                return Err(err);
            }
            return Ok(None);
        }
        Ok(Some(Value::NativeInt(new_buffer(e, vm, a[0].as_i32()?, a[1].as_i32()?, a[2].as_i32()?)?)))
    });
    on(vm, e, CB, &["DestroyBuffer"], 1, true, |e, vm, a| {
        if let Value::NativeInt(p) = vm.get_field(a[0].as_object()?, "m_Ptr")? {
            if let Some(b) = buffers(e)?.remove(&p) { vm.release_domain_storage(b.base)?; }
            e.gfx()?.material_buffers.retain(|_, ptr| *ptr != p);
        }
        vm.set_field(a[0].as_object()?, "m_Ptr", Value::NativeInt(0))?;
        Ok(None)
    });
    on(vm, e, CB, &["get_count"], 0, false, |e, vm, a| { let p = ptr(vm, &a[0])?; Ok(Some(Value::I32(buffers(e)?.get(&p).map_or(0, |b| b.count) as i32))) });
    on(vm, e, CB, &["get_stride"], 0, false, |e, vm, a| { let p = ptr(vm, &a[0])?; Ok(Some(Value::I32(buffers(e)?.get(&p).map_or(0, |b| b.stride) as i32))) });
    on(vm, e, CB, &["IsValid"], 0, false, |e, vm, a| {
        let valid = matches!(vm.get_field(a[0].as_object()?, "m_Ptr")?, Value::NativeInt(p) if p != 0 && buffers(e).is_ok_and(|b| b.contains_key(&p)));
        Ok(Some(Value::I32(i32::from(valid))))
    });
    for owner in [CB, GB] {
        on(vm, e, owner, &["InternalSetData"], 5, false, |e, vm, a| transfer(e, vm, a, true));
    }
    on(vm, e, CB, &["InternalGetData"], 5, false, |e, vm, a| transfer(e, vm, a, false));
    on(vm, e, CB, &["SetCounterValue"], 1, false, |e, vm, a| {
        let p = ptr(vm, &a[0])?;
        let v = a[1].as_i32()? as u32;
        if let Some(b) = buffers(e)?.get_mut(&p) { b.counter = v; }
        Ok(None)
    });
    // CopyCount writes the append/counter value as a uint at dstOffsetBytes.
    on(vm, e, CB, &["CopyCount"], 3, true, |e, vm, a| {
        let (src, dst) = (ptr(vm, &a[0])?, ptr(vm, &a[1])?);
        let offset = index(&a[2])?;
        let g = buffers(e)?;
        let counter = g.get(&src).filter(|b| b.kind & 3 != 0).map_or(0, |b| b.counter);
        let b = *g.get(&dst).ok_or_else(|| host("ComputeBuffer handle"))?;
        vm.write_native(range(b, offset, 4)?, &counter.to_le_bytes())?;
        Ok(None)
    });
    for owner in [CB, GB] {
        on(vm, e, owner, &["InternalSetNativeData"], 5, false, |e, vm, a| {
            let b = lookup(e, vm, &a[0])?;
            let count = index(&a[4])?;
            let width = index(&a[5])?;
            let (from, size) = transfer_range(index(&a[2])?, count, width)?;
            let (to, _) = transfer_range(index(&a[3])?, count, width)?;
            let dest = range(b, to, size)?;
            let src = (a[1].as_native_int()? as usize).checked_add(from).ok_or_else(|| host("native buffer offset overflow"))?;
            vm.move_guest_memory(dest, src, size)?;
            Ok(None)
        });
        // No native graphics buffer object is exposed.
        on(vm, e, owner, &["GetNativeBufferPtr"], 0, false, |_, _, _| Ok(Some(Value::NativeInt(0))));
    }
    // Buffer names are a graphics-debugger label.
    on(vm, e, CB, &["SetName"], 1, false, |_, _, _| Ok(None));
    // GraphicsBuffer (2019.4) shares the CPU buffers.
    on(vm, e, GB, &["InitBuffer"], 3, true, |e, vm, a| Ok(Some(Value::NativeInt(new_buffer(e, vm, a[1].as_i32()?, a[2].as_i32()?, a[0].as_i32()?)?))));
    on(vm, e, GB, &["DestroyBuffer"], 1, true, |e, vm, a| {
        if let Value::NativeInt(p) = vm.get_field(a[0].as_object()?, "m_Ptr")? {
            if let Some(b) = buffers(e)?.remove(&p) { vm.release_domain_storage(b.base)?; }
        }
        vm.set_field(a[0].as_object()?, "m_Ptr", Value::NativeInt(0))?;
        Ok(None)
    });
    on(vm, e, GB, &["get_count"], 0, false, |e, vm, a| { let p = ptr(vm, &a[0])?; Ok(Some(Value::I32(buffers(e)?.get(&p).map_or(0, |b| b.count) as i32))) });
    on(vm, e, GB, &["get_stride"], 0, false, |e, vm, a| { let p = ptr(vm, &a[0])?; Ok(Some(Value::I32(buffers(e)?.get(&p).map_or(0, |b| b.stride) as i32))) });
    on(vm, e, CB, &["INTERNAL_CALL_GetNativeBufferPtr"], 2, true, |_, vm, a| {
        let p = ptr(vm, &a[0])?;
        put(vm, &a[1], Value::NativeInt(p))?;
        Ok(None)
    });

    modern::install(vm, e);

    // ---- ComputeShader ----
    on(vm, e, CS, &["FindKernel"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let name = crate::native::text(vm, &a[1])?;
        let found = kernels(e, id)?.iter().position(|k| *k == name);
        match found {
            Some(i) => Ok(Some(Value::I32(i as i32))),
            None => Err(host(format!("ComputeShader kernel {name} not found"))),
        }
    });
    on(vm, e, CS, &["HasKernel"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let name = crate::native::text(vm, &a[1])?;
        Ok(Some(Value::I32(i32::from(kernels(e, id)?.contains(&name)))))
    });
    on(vm, e, CS, &["GetKernelThreadGroupSizes"], 4, false, |_, vm, a| {
        for out in &a[2..5] {
            put(vm, out, Value::I32(1))?;
        }
        Ok(None)
    });
    on(vm, e, CS, &["SetFloat"], 2, false, |e, _, a| param(e, &a[0], a[1].as_i32()?.to_string(), managed::Value::Float(f64::from(f32_arg(&a[2])?))).map(|_| None));
    on(vm, e, CS, &["SetInt"], 2, false, |e, _, a| param(e, &a[0], a[1].as_i32()?.to_string(), managed::Value::Int(i64::from(a[2].as_i32()?))).map(|_| None));
    for (names, arity, vector, is_static) in [
        (&["SetVector_Injected"][..], 2usize, true, false), (&["INTERNAL_CALL_SetVector"], 3, true, true),
        (&["SetMatrix_Injected"], 2, false, false), (&["INTERNAL_CALL_SetMatrix"], 3, false, true),
    ] {
        on(vm, e, CS, names, arity, is_static, move |e, vm, a| {
            let v = if vector { e.layouts.vec4(vm, &a[2])?.to_array().to_vec() } else { e.layouts.mat4(vm, &a[2])?.to_cols_array().to_vec() };
            param(e, &a[0], a[1].as_i32()?.to_string(), managed::Value::Floats(v))?;
            Ok(None)
        });
    }
    for name in ["Internal_SetFloats", "SetFloatArray", "Internal_SetInts", "SetIntArray", "SetVectorArray", "SetMatrixArray"] {
        on(vm, e, CS, &[name], 2, false, |e, vm, a| {
            let mut flat = Vec::new();
            if !a[2].is_null() {
                for v in vm.array_values(&a[2])? {
                    match v {
                        Value::Struct(ref sv) => {
                            let name = vm.type_name(&sv.ty)?;
                            flat.extend(e.layouts.read(vm, &name, &v)?);
                        }
                        Value::I32(i) => flat.push(i as f32),
                        other => flat.push(f32_arg(&other)?),
                    }
                }
            }
            param(e, &a[0], a[1].as_i32()?.to_string(), managed::Value::Floats(flat))?;
            Ok(None)
        });
    }
    for name in ["SetTexture", "SetBuffer"] {
        on(vm, e, CS, &[name], 3, false, |e, _, a| {
            let target = e.world()?.try_id(&a[3]).map_or(0, i64::from);
            param(e, &a[0], format!("{}.{}", a[1].as_i32()?, a[2].as_i32()?), managed::Value::Int(target))?;
            Ok(None)
        });
    }
    // 2019.4 SetTexture(kernel, name, texture, mip) / SetRenderTexture(…,
    // mip, element): the bound texture (the mip/sub-element are not used
    // as kernels do not execute).
    on(vm, e, CS, &["SetTexture"], 4, false, |e, _, a| {
        let target = e.world()?.try_id(&a[3]).map_or(0, i64::from);
        param(e, &a[0], format!("{}.{}", a[1].as_i32()?, a[2].as_i32()?), managed::Value::Int(target))?;
        Ok(None)
    });
    on(vm, e, CS, &["SetRenderTexture"], 5, false, |e, _, a| {
        let target = e.world()?.try_id(&a[3]).map_or(0, i64::from);
        param(e, &a[0], format!("{}.{}", a[1].as_i32()?, a[2].as_i32()?), managed::Value::Int(target))?;
        Ok(None)
    });
    on(vm, e, CS, &["SetTextureFromGlobal"], 3, false, |e, _, a| {
        param(e, &a[0], format!("{}.{}", a[1].as_i32()?, a[2].as_i32()?), managed::Value::Int(-i64::from(a[3].as_i32()?)))?;
        Ok(None)
    });
    on(vm, e, CS, &["Dispatch"], 4, false, |e, _, a| dispatch(e, &a[0], a[1].as_i32()?));
    on(vm, e, CS, &["Internal_DispatchIndirect"], 3, false, |e, _, a| dispatch(e, &a[0], a[1].as_i32()?));
}

/// Store light indices as raw 32-bit words, as with SetData(NativeArray).
pub(super) fn fill_indices(e: &Engine, vm:&mut Runtime,buffer:&Value,indices:&[i32])->R<()>{
    let p=ptr(vm,buffer)?;
    let mut all=buffers(e)?;
    let b=all.get_mut(&p).ok_or_else(||host("released light-index buffer"))?;
    if b.stride!=4 || b.count<indices.len(){return Err(host("light-index buffer capacity or stride mismatch"))}
    for (i,v) in indices.iter().enumerate(){vm.write_native(b.base + i * 4, &v.to_le_bytes())?;}
    Ok(())
}


// Unity 2017 RVA 471D80 reads the first word of each cull row and
// uploads a contiguous Int32 stream. The current CPU ComputeBuffer adapter
// consumes real raw words with stride 4; other byte-stride overlays are not
// exposed as supported here.
pub(super) fn fill_indices_2017(
    e: &Engine,
    vm: &mut Runtime,
    buffer: &Value,
    indices: &[i32],
) -> R<()> {
    const CAPACITY: &str =
        "FillLightIndices Compute buffer size must be big enough to hold the full light index count.";
    if buffer.is_null() {
        e.warn(CAPACITY);
        return Ok(());
    }
    let p = vm.get_field(buffer.as_object()?, "m_Ptr")?.as_native_int()?;
    let mut all = buffers(e)?;
    let Some(b) = all.get_mut(&p) else {
        e.warn(CAPACITY);
        return Ok(());
    };
    if b.count.saturating_mul(b.stride) < indices.len().saturating_mul(4) {
        e.warn(CAPACITY);
        return Ok(());
    }
    if indices.is_empty() {
        return Ok(());
    }
    if b.stride != 4 {
        return Err(host("Unity 2017 light-index upload requires a CPU stride-4 buffer"));
    }
    for (i, v) in indices.iter().enumerate() {
        vm.write_native(b.base + i * 4, &v.to_le_bytes())?;
    }
    Ok(())
}
