// SPDX-License-Identifier: MPL-2.0
//! `AsyncGPUReadback` of textures and CPU-backed compute buffers.
//!
//! A request copies the texture's current pixels (base level, Unity's
//! bottom-up row order) in the requested region and destination format,
//! and completes at the start of the next frame, when its completion
//! callback runs; `WaitForCompletion` and `WaitAllRequests` complete
//! immediately. Data stays readable through the frame after completion.
//! Textures keep only their base level on the CPU here, so requests for
//! other mip levels, for formats without an uncompressed encoding, or for
//! textures without pixels report `hasError`. Compute uploads are readable
//! without executing GPU kernels. A NativeArray destination must stay alive
//! in the same CLR allocation generation until completion.
use super::{material, on};
use crate::native::bind::extras::{get_field, put_fields};
use crate::native::math::boolean;
use crate::native::{Engine, R, Shared, host};
use crysirror_dotnet::clr::heap::RootedObject;
use crysirror_dotnet::clr::runtime::NativeBufferBorrow;
use crysirror_dotnet::clr::{Runtime, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

struct Destination {
    addr: usize,
    generation: NativeBufferBorrow,
}

struct Request {
    /// Immutable staging image owned by the session until retirement.
    base: Option<usize>,
    layer_size: usize,
    dimensions: [i32; 3],
    destination: Option<Destination>,
    error: bool,
    completed: Option<i32>,
    callback: Option<Arc<RootedObject>>,
}

#[derive(Default)]
pub(crate) struct Requests {
    live: BTreeMap<isize, Request>,
    next: isize,
}

fn requests(e: &Engine) -> R<std::sync::MutexGuard<'_, Requests>> {
    e.readbacks.lock().map_err(|_| host("readback lock"))
}

fn handle(vm: &Runtime, v: &Value) -> R<isize> {
    get_field(vm, v, "m_Ptr")?.as_native_int()
}

fn put_request(vm: &mut Runtime, out: &Value, h: isize) -> R<()> {
    put_fields(
        vm,
        out,
        &[("m_Ptr", Value::NativeInt(h)), ("m_Version", Value::I32(1))],
    )
}

/// The texture's format as a TextureFormat id (GraphicsFormat mapped).
fn source_format(e: &Engine, id: i32) -> R<i32> {
    let (f, _) = material::asset_fields(e, id)?;
    if let Some(t) = f.int("m_TextureFormat") {
        return Ok(t as i32);
    }
    match f.int("m_GraphicsFormat").or_else(|| f.int("m_ColorFormat")) {
        Some(g) => super::graphics_format::texture_id(g as i32),
        None => Ok(4),
    }
}

/// Bytes of the region in `format`, bottom-up rows; None on error.
fn capture(
    e: &Engine,
    id: i32,
    mip: i32,
    region: Option<[i32; 6]>,
    format: Option<i32>,
) -> R<Option<(Vec<Vec<u8>>, [i32; 3])>> {
    let volume = e.gfx()?.volumes.get(&id).map(|v| v.published_level(mip));
    if let Some(level) = volume {
        let Some(([w, h, d], data)) = level else {
            return Ok(None);
        };
        let [x, rw, y, rh, z, depth] = region.unwrap_or([0, w as i32, 0, h as i32, 0, d as i32]);
        if [(x, rw, w), (y, rh, h), (z, depth, d)]
            .iter()
            .any(|&(a, n, dim)| a < 0 || n <= 0 || a as usize + n as usize > dim)
        {
            return Ok(None);
        }
        let fmt = match format {
            Some(f) => f,
            None => source_format(e, id)?,
        };
        let mut layers = Vec::new();
        for layer in z..z + depth {
            let mut bytes = Vec::new();
            for row in y..y + rh {
                let start = (layer as usize * h + row as usize) * w + x as usize;
                bytes.extend_from_slice(data[start..start + rw as usize].as_flattened());
            }
            layers.push(super::material::textures::encode_texels(&bytes, fmt)?);
        }
        return Ok(Some((layers, [rw, rh, depth])));
    }
    if mip != 0 {
        return Ok(None);
    }
    let Some(p) = material::pixels(e, id)? else {
        return Ok(None);
    };
    let edits = e.gfx()?.texture_edits.get(&id).cloned();
    let p = edits.unwrap_or(p);
    let (w, h) = (p.width as i32, p.height as i32);
    let [x, rw, y, rh, z, depth] = region.unwrap_or([0, w, 0, h, 0, 1]);
    if x < 0 || y < 0 || rw <= 0 || rh <= 0 || rw > w - x || rh > h - y || z != 0 || depth != 1 {
        return Ok(None);
    }
    let bottom_up = super::material::textures::flip_rows(&p.rgba, p.width, p.height);
    let mut block = Vec::with_capacity((rw * rh * 4) as usize);
    for row in y..y + rh {
        let start = ((row * w + x) * 4) as usize;
        block.extend_from_slice(&bottom_up[start..start + (rw * 4) as usize]);
    }
    let format = match format {
        Some(f) => f,
        None => source_format(e, id)?,
    };
    match super::material::textures::encode_texels(&block, format) {
        Ok(bytes) => Ok(Some((vec![bytes], [rw, rh, depth]))),
        Err(_) => Ok(None),
    }
}

enum Source {
    Buffer(usize, usize),
    Texture(Vec<Vec<u8>>, [i32; 3]),
}

fn stage(vm: &mut Runtime, source: Option<Source>, desc: Option<&Value>) -> R<Request> {
    let mut r = Request {
        base: None,
        layer_size: 0,
        dimensions: [0; 3],
        destination: None,
        error: true,
        completed: None,
        callback: None,
    };
    let Some(source) = source else { return Ok(r) };
    let (layer_size, dims) = match &source {
        Source::Buffer(_, len) => (*len, [*len as i32, 1, 1]),
        Source::Texture(layers, dims) => {
            let Some(first) = layers.first() else {
                return Ok(r);
            };
            if layers.len() != dims[2] as usize || layers.iter().any(|l| l.len() != first.len()) {
                return Err(host("readback layer layout mismatch"));
            }
            (first.len(), *dims)
        }
    };
    let size = layer_size
        .checked_mul(dims[2] as usize)
        .filter(|n| *n > 0 && *n <= i32::MAX as usize)
        .ok_or_else(|| host("readback size out of range"))?;
    if let Some(desc) = desc {
        // AsyncRequestNativeArrayData on standalone 64-bit Mono.
        let bytes = vm.read_native(desc.as_native_int()? as usize, 16)?;
        let addr = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
        let capacity = i64::from_le_bytes(bytes[8..].try_into().unwrap());
        if capacity < size as i64 {
            return Ok(r);
        }
        r.destination = Some(Destination {
            addr,
            generation: vm.borrow_native_buffer(addr, size)?,
        });
    }
    let base = vm.allocate_domain_storage(size, 16)?;
    let written = match source {
        Source::Buffer(src, len) => vm.move_guest_memory(base, src, len),
        Source::Texture(layers, _) => layers
            .iter()
            .enumerate()
            .try_for_each(|(i, l)| vm.write_native(base + i * layer_size, l)),
    };
    if let Err(err) = written {
        vm.release_domain_storage(base)?;
        return Err(err);
    }
    r.base = Some(base);
    r.layer_size = layer_size;
    r.dimensions = dims;
    r.error = false;
    Ok(r)
}

fn submit(
    e: &Engine,
    vm: &mut Runtime,
    a: &[Value],
    src: Option<Source>,
    into: bool,
) -> R<Option<Value>> {
    let mut q = requests(e)?;
    let h = q
        .next
        .checked_add(1)
        .ok_or_else(|| host("readback handle overflow"))?;
    let into = into && !matches!(a[a.len() - 2], Value::Null | Value::NativeInt(0));
    let r = stage(vm, src, into.then(|| &a[a.len() - 2]))?;
    if let Err(err) = put_request(vm, &a[a.len() - 1], h) {
        if let Some(base) = r.base {
            vm.release_domain_storage(base)?;
        }
        return Err(err);
    }
    q.next = h;
    q.live.insert(h, r);
    Ok(None)
}

fn types(e: &Engine) -> (&'static str, &'static str) {
    if e.unity_version.starts_with("2018.1.") {
        (
            "UnityEngine.Experimental.Rendering.AsyncGPUReadback",
            "UnityEngine.Experimental.Rendering.AsyncGPUReadbackRequest",
        )
    } else {
        (
            "UnityEngine.Rendering.AsyncGPUReadback",
            "UnityEngine.Rendering.AsyncGPUReadbackRequest",
        )
    }
}

impl Request {
    fn publish(&mut self, vm: &mut Runtime, frame: i32) -> R<()> {
        if let (Some(base), Some(dst)) = (self.base, &self.destination) {
            let size = self.layer_size * self.dimensions[2] as usize;
            if vm.borrow_native_buffer(dst.addr, size).ok() == Some(dst.generation) {
                vm.move_guest_memory(dst.addr, base, size)?;
            } else {
                self.error = true;
            }
        }
        self.completed = Some(frame);
        Ok(())
    }

    fn address(&self, vm: &Runtime, layer: i32) -> R<usize> {
        if self.completed.is_none() || self.error || !(0..self.dimensions[2]).contains(&layer) {
            return Err(host("AsyncGPUReadbackRequest data is not available"));
        }
        let base = if let Some(dst) = &self.destination {
            if vm.borrow_native_buffer(dst.addr, self.layer_size * self.dimensions[2] as usize)?
                != dst.generation
            {
                return Err(host("expired readback destination"));
            }
            dst.addr
        } else {
            self.base.ok_or_else(|| host("readback data missing"))?
        };
        Ok(base + self.layer_size * layer as usize)
    }
}

/// Complete pending requests (callbacks run in submission order) and
/// release requests completed before the previous frame.
fn complete(e: &Engine, vm: &mut Runtime, only: Option<isize>) -> R<()> {
    let frame = e.clock()?.frame;
    let callbacks: Vec<(isize, Value)> = {
        let mut q = requests(e)?;
        let mut out = Vec::new();
        for (&h, r) in q.live.iter_mut() {
            if r.completed.is_some() || only.is_some_and(|o| o != h) {
                continue;
            }
            r.publish(vm, frame)?;
            if let Some(cb) = &r.callback {
                out.push((h, Value::Object(cb.object())));
            }
        }
        out
    };
    for (h, cb) in callbacks {
        let ty = e.managed_type(vm, types(e).1)?;
        let Value::Struct(mut req) = vm.default_value(&ty)? else {
            return Err(host("AsyncGPUReadbackRequest layout"));
        };
        let fields: Vec<_> = req.fields.iter().map(|(f, _)| f.clone()).collect();
        for f in fields {
            match vm.assembly(f.assembly)?.field(f.token)?.name.as_str() {
                "m_Ptr" => {
                    req.fields.insert(f, Value::NativeInt(h));
                }
                "m_Version" => {
                    req.fields.insert(f, Value::I32(1));
                }
                _ => {}
            }
        }
        let cb_ty = vm.runtime_type(&cb)?;
        let invoke = {
            let asm = vm.assembly(cb_ty.assembly)?;
            asm.type_def(cb_ty.token)?
                .methods
                .iter()
                .copied()
                .find(|&t| asm.method(t).is_ok_and(|m| m.name == "Invoke"))
        };
        let Some(invoke) = invoke else {
            return Err(host("AsyncGPUReadback callback without Invoke"));
        };
        let invoke = crysirror_dotnet::clr::MethodHandle::new(cb_ty.assembly, invoke);
        crate::native::lifecycle::guarded(e, vm, "AsyncGPUReadback callback", |vm| {
            vm.invoke(invoke, &[cb.clone(), Value::Struct(req)])
        })?;
    }
    Ok(())
}

/// Frame start: complete last frame's requests; free expired data.
pub(crate) fn frame(e: &Engine, vm: &mut Runtime) -> R<()> {
    if requests(e)?.live.is_empty() {
        return Ok(());
    }
    let frame = e.clock()?.frame;
    let mut q = requests(e)?;
    let expired: Vec<_> = q
        .live
        .iter()
        .filter(|(_, r)| r.completed.is_some_and(|c| frame.saturating_sub(c) > 1))
        .map(|(&h, r)| (h, r.base))
        .collect();
    for (h, base) in expired {
        if let Some(base) = base {
            vm.release_domain_storage(base)?;
        }
        q.live.remove(&h);
    }
    drop(q);
    complete(e, vm, None)
}

pub(crate) fn install(vm: &mut Runtime, e: &Shared) {
    let (api, request) = types(e);
    for (name, arity, slice, into) in [
        ("Request_Internal_ComputeBuffer_1_Injected", 2, false, false),
        ("Request_Internal_ComputeBuffer_2_Injected", 4, true, false),
        ("Request_Internal_ComputeBuffer_3_Injected", 3, false, true),
        ("Request_Internal_ComputeBuffer_4_Injected", 5, true, true),
        // Since 2020.1 every form carries a destination, null without one.
        ("Request_Internal_ComputeBuffer_1_Injected", 3, false, true),
        ("Request_Internal_ComputeBuffer_2_Injected", 5, true, true),
        ("Request_Internal_GraphicsBuffer_1_Injected", 3, false, true),
        ("Request_Internal_GraphicsBuffer_2_Injected", 5, true, true),
    ] {
        on(vm, e, api, &[name], arity, true, move |e, vm, a| {
            let slice = if slice {
                Some((a[1].as_i32()?, a[2].as_i32()?))
            } else {
                None
            };
            let src = super::compute::readback_range(e, vm, &a[0], slice)?
                .map(|(base, size)| Source::Buffer(base, size));
            submit(e, vm, a, src, into)
        });
    }
    for (name, arity, region, convert, into) in [
        (
            "Request_Internal_Texture_1_Injected",
            3,
            false,
            false,
            false,
        ),
        ("Request_Internal_Texture_2_Injected", 4, false, true, false),
        ("Request_Internal_Texture_3_Injected", 9, true, false, false),
        ("Request_Internal_Texture_4_Injected", 10, true, true, false),
        ("Request_Internal_Texture_5_Injected", 4, false, false, true),
        ("Request_Internal_Texture_6_Injected", 5, false, true, true),
        ("Request_Internal_Texture_7_Injected", 11, true, true, true),
        ("Request_Internal_Texture_1_Injected", 4, false, false, true),
        ("Request_Internal_Texture_2_Injected", 5, false, true, true),
        ("Request_Internal_Texture_3_Injected", 10, true, false, true),
        ("Request_Internal_Texture_4_Injected", 11, true, true, true),
    ] {
        on(vm, e, api, &[name], arity, true, move |e, vm, a| {
            let id = e.world()?.id(&a[0])?;
            let rect = if region {
                Some([
                    a[2].as_i32()?,
                    a[3].as_i32()?,
                    a[4].as_i32()?,
                    a[5].as_i32()?,
                    a[6].as_i32()?,
                    a[7].as_i32()?,
                ])
            } else {
                None
            };
            let format = if convert {
                let f = a[if region { 8 } else { 2 }].as_i32()?;
                if super::generated_wrappers::release(&e.unity_version) >= 2019 {
                    let Ok(mapped) = super::graphics_format::texture_id(f) else {
                        return submit(e, vm, a, None, into);
                    };
                    Some(mapped)
                } else {
                    Some(f)
                }
            } else {
                None
            };
            let src =
                capture(e, id, a[1].as_i32()?, rect, format)?.map(|(l, d)| Source::Texture(l, d));
            submit(e, vm, a, src, into)
        });
    }
    // Requests complete at the frame start whichever loop runs.
    on(vm, e, request, &["GetForcePlayerLoopUpdate_Injected"], 1, true, |_, _, _| Ok(boolean(false)));
    on(vm, e, request, &["SetForcePlayerLoopUpdate_Injected"], 2, true, |_, _, _| Ok(None));
    on(vm, e, api, &["WaitAllRequests"], 0, true, |e, vm, _| {
        complete(e, vm, None)?;
        Ok(None)
    });

    on(vm, e, request, &["IsDone_Injected"], 1, true, |e, vm, a| {
        let h = handle(vm, &a[0])?;
        Ok(boolean(
            requests(e)?
                .live
                .get(&h)
                .is_none_or(|r| r.completed.is_some()),
        ))
    });
    on(
        vm,
        e,
        request,
        &["HasError_Injected"],
        1,
        true,
        |e, vm, a| {
            let h = handle(vm, &a[0])?;
            Ok(boolean(requests(e)?.live.get(&h).is_none_or(|r| r.error)))
        },
    );
    on(
        vm,
        e,
        request,
        &["WaitForCompletion_Injected", "Update_Injected"],
        1,
        true,
        |e, vm, a| {
            let h = handle(vm, &a[0])?;
            complete(e, vm, Some(h))?;
            Ok(None)
        },
    );
    for (name, field) in [
        ("GetWidth_Injected", 0usize),
        ("GetHeight_Injected", 1),
        ("GetDepth_Injected", 2),
        ("GetLayerCount_Injected", 3),
        ("GetLayerDataSize_Injected", 4),
    ] {
        on(vm, e, request, &[name], 1, true, move |e, vm, a| {
            let h = handle(vm, &a[0])?;
            let q = requests(e)?;
            let Some(r) = q.live.get(&h) else {
                return Ok(Some(Value::I32(0)));
            };
            Ok(Some(Value::I32(match field {
                0..=2 => r.dimensions[field],
                3 => r.dimensions[2],
                _ => r.layer_size as i32,
            })))
        });
    }
    on(
        vm,
        e,
        request,
        &["SetScriptingCallback_Injected"],
        2,
        true,
        |e, vm, a| {
            let h = handle(vm, &a[0])?;
            let cb = match &a[1] {
                Value::Object(o) => Some(Arc::new(vm.root(*o)?)),
                _ => None,
            };
            if let Some(r) = requests(e)?.live.get_mut(&h) {
                r.callback = cb;
            }
            Ok(None)
        },
    );
    on(
        vm,
        e,
        request,
        &["GetDataRaw_Injected"],
        2,
        true,
        |e, vm, a| {
            let h = handle(vm, &a[0])?;
            let layer = a[1].as_i32()?;
            let q = requests(e)?;
            let r = q
                .live
                .get(&h)
                .ok_or_else(|| host("expired AsyncGPUReadbackRequest"))?;
            Ok(Some(Value::NativeInt(r.address(vm, layer)? as isize)))
        },
    );
}

#[cfg(test)]
mod tests;
