// SPDX-License-Identifier: MPL-2.0
//! 2019.4 UIElements renderer (UIR) device calls.
//!
//! - GPU buffers (2FA450/2FB160) are CPU byte stores filled by
//!   `UpdateBufferRanges` from guest ranges {offsetFromWriteStart, size,
//!   source} at a byte write start.
//! - `DrawRanges` (2FA960) draws u16-indexed triangle ranges {firstIndex,
//!   indexCount, minIndexVal, vertsReferenced} with the pass material set
//!   by `Material.SetPass`, as GL immediate triangles (presented below the
//!   screen-space canvases). A UIR vertex is position, tint, uv,
//!   xformClipPages, idsFlags and opacity/page bytes (36 bytes); its
//!   transform is row triple `idsFlags.x` of the material's `_Transforms`
//!   vector array, and text vertices (flags 1) sample `_FontTex`.
//! - CPU fences pass at once (device work completes when issued); the
//!   render thread is the main thread. Scissor state is kept and reported
//!   but not applied to the presented triangles.
//! - The player-loop callback runs `RepaintOverlayPanels` once per frame
//!   after cameras (2FB150 from the display loop 793A10); device-reset
//!   notifications never fire because the device is never lost.
use super::{material, on};
use crate::native::{Engine, R, Shared, host, math::{boolean, put}};
use crysirror_dotnet::clr::{Runtime, Value};
use glam::{Mat4, Vec3, Vec4};
use std::collections::BTreeMap;

const UTIL: &str = "UnityEngine.UIElements.UIR.Utility";
const VERTEX: usize = 36;

#[derive(Default)]
pub(crate) struct Uir {
    next: isize,
    buffers: BTreeMap<isize, Vec<u8>>,
    fence: u32,
    scissor: Option<[i32; 4]>,
    overlay_callback: bool,
    device_events: bool,
}

fn uir(e: &Engine) -> R<std::sync::MutexGuard<'_, Uir>> {
    e.uir.lock().map_err(|_| host("UIR lock"))
}

/// Run the registered overlay-panel repaint for this frame.
pub(crate) fn repaint_overlays(e: &Engine, vm: &mut Runtime) -> R<()> {
    if !uir(e)?.overlay_callback {
        return Ok(());
    }
    let ty = e.managed_type(vm, "UnityEngine.UIElements.UIElementsRuntimeUtility")?;
    vm.invoke_static(ty.assembly, "UnityEngine.UIElements.UIElementsRuntimeUtility", "RepaintOverlayPanels", &[])?;
    Ok(())
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != "2019.4.9f1" {
        return;
    }
    on(vm, e, UTIL, &["AllocateBuffer"], 3, true, |e, _, a| {
        let count = usize::try_from(a[0].as_i32()?).map_err(|_| host("negative UIR buffer size"))?;
        let stride = usize::try_from(a[1].as_i32()?).map_err(|_| host("negative UIR element stride"))?;
        let mut u = uir(e)?;
        u.next += 1;
        let id = u.next;
        u.buffers.insert(id, vec![0; count * stride]);
        Ok(Some(Value::NativeInt(id)))
    });
    on(vm, e, UTIL, &["FreeBuffer"], 1, true, |e, _, a| {
        uir(e)?.buffers.remove(&a[0].as_native_int()?);
        Ok(None)
    });
    on(vm, e, UTIL, &["UpdateBufferRanges"], 5, true, |e, vm, a| {
        let id = a[0].as_native_int()?;
        let (ranges, count) = (a[1].as_native_int()? as usize, a[2].as_i32()?.max(0) as usize);
        let start = a[3].as_i32()?.max(0) as usize;
        let raw = if count == 0 { Vec::new() } else { vm.read_native(ranges, count * 16)? };
        for r in raw.chunks_exact(16) {
            let offset = u32::from_le_bytes(r[0..4].try_into().unwrap()) as usize;
            let size = u32::from_le_bytes(r[4..8].try_into().unwrap()) as usize;
            let source = u64::from_le_bytes(r[8..16].try_into().unwrap()) as usize;
            let bytes = vm.read_native(source, size)?;
            let mut u = uir(e)?;
            let buffer = u.buffers.get_mut(&id).ok_or_else(|| host("released UIR buffer"))?;
            let at = start + offset;
            let end = at.checked_add(size).filter(|&n| n <= buffer.len()).ok_or_else(|| host("UIR buffer update outside the buffer"))?;
            buffer[at..end].copy_from_slice(&bytes);
        }
        Ok(None)
    });
    on(vm, e, UTIL, &["SetVectorArray"], 4, true, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let name = e.gfx()?.property_name(a[1].as_i32()?);
        let count = a[3].as_i32()?.max(0) as usize;
        let bytes = vm.read_native(a[2].as_native_int()? as usize, count * 16)?;
        let values: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        material::update_material(e, vm, id, |d| {
            d.arrays.insert(name.clone(), values.clone());
        })?;
        Ok(None)
    });
    on(vm, e, UTIL, &["DrawRanges"], 5, true, |e, vm, a| {
        let (ib, vb) = (a[0].as_native_int()?, a[1].as_native_int()?);
        let stride = a[2].as_i32()?.max(VERTEX as i32) as usize;
        let (ranges, count) = (a[3].as_native_int()? as usize, a[4].as_i32()?.max(0) as usize);
        let raw = if count == 0 { Vec::new() } else { vm.read_native(ranges, count * 16)? };
        let (indices, vertices) = {
            let u = uir(e)?;
            (u.buffers.get(&ib).cloned().ok_or_else(|| host("released UIR index buffer"))?, u.buffers.get(&vb).cloned().ok_or_else(|| host("released UIR vertex buffer"))?)
        };
        let (pass, main) = {
            let g = e.gfx()?;
            (g.gl.pass_material, g.gl.pass_texture)
        };
        let (transforms, font_texture) = match pass {
            Some(m) => {
                let data = material::material(e, vm, m)?;
                (data.arrays.get("_Transforms").cloned().unwrap_or_default(), data.textures.get("_FontTex").and_then(|t| t.texture))
            }
            None => (Vec::new(), None),
        };
        let vertex = |i: usize| -> Option<((Vec3, Vec4, Vec3), bool)> {
            let v = vertices.get(i * stride..i * stride + VERTEX)?;
            let mut p = Vec3::new(f32_at(v, 0), f32_at(v, 4), f32_at(v, 8));
            let tint = Vec4::new(v[12] as f32, v[13] as f32, v[14] as f32, v[15] as f32) / 255.;
            let uv = Vec3::new(f32_at(v, 16), f32_at(v, 20), 0.);
            let (xform, flags) = (v[28] as usize, v[31]);
            if let Some(rows) = transforms.get(xform * 12..xform * 12 + 12) {
                let m = Mat4::from_cols_array(&[rows[0], rows[4], rows[8], 0., rows[1], rows[5], rows[9], 0., rows[2], rows[6], rows[10], 0., rows[3], rows[7], rows[11], 1.]);
                p = m.transform_point3(p);
            }
            Some(((p, tint, uv), flags == 1))
        };
        let mut solid = Vec::new();
        let mut text = Vec::new();
        for r in raw.chunks_exact(16) {
            let first = i32::from_le_bytes(r[0..4].try_into().unwrap()).max(0) as usize;
            let n = i32::from_le_bytes(r[4..8].try_into().unwrap()).max(0) as usize;
            for tri in (first..first + n).collect::<Vec<_>>().chunks_exact(3) {
                let corners: Option<Vec<_>> = tri
                    .iter()
                    .map(|&k| indices.get(k * 2..k * 2 + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).and_then(vertex))
                    .collect();
                let Some(corners) = corners else { continue };
                let is_text = corners[0].1;
                let target = if is_text { &mut text } else { &mut solid };
                target.extend(corners.into_iter().map(|c| c.0));
            }
        }
        let mut g = e.gfx()?;
        let mvp = g.gl.projection * g.gl.model_view;
        if !solid.is_empty() {
            g.gl.primitives.push((4, mvp, solid, main, None));
        }
        if !text.is_empty() {
            g.gl.primitives.push((4, mvp, text, font_texture, None));
        }
        Ok(None)
    });
    on(vm, e, UTIL, &["SetScissorRect_Injected"], 1, true, |e, vm, a| {
        let r = crate::native::math::deref(vm, &a[0])?;
        let m = |n: &str| super::physics::member(vm, &r, n).and_then(|v| v.as_i32());
        let rect = [m("m_XMin")?, m("m_YMin")?, m("m_Width")?, m("m_Height")?];
        uir(e)?.scissor = Some(rect);
        Ok(None)
    });
    on(vm, e, UTIL, &["DisableScissor"], 0, true, |e, _, _| {
        uir(e)?.scissor = None;
        Ok(None)
    });
    on(vm, e, UTIL, &["IsScissorEnabled"], 0, true, |e, _, _| Ok(boolean(uir(e)?.scissor.is_some())));
    on(vm, e, UTIL, &["InsertCPUFence"], 0, true, |e, _, _| {
        let mut u = uir(e)?;
        u.fence = u.fence.wrapping_add(1).max(1);
        Ok(Some(Value::I32(u.fence as i32)))
    });
    on(vm, e, UTIL, &["CPUFencePassed"], 1, true, |_, _, _| Ok(boolean(true)));
    on(vm, e, UTIL, &["WaitForCPUFencePassed"], 1, true, |_, _, _| Ok(None));
    on(vm, e, UTIL, &["SyncRenderThread"], 0, true, |_, _, _| Ok(None));
    on(vm, e, UTIL, &["NotifyOfUIREvents"], 1, true, |e, _, a| {
        uir(e)?.device_events = a[0].as_i32()? != 0;
        Ok(None)
    });
    // D3D flips the projection while a render texture is the target.
    on(vm, e, UTIL, &["GetInvertProjectionMatrix"], 0, true, |e, _, _| Ok(boolean(e.gfx()?.active_render_texture.is_some())));
    on(vm, e, UTIL, &["GetActiveViewport_Injected"], 1, true, |e, vm, a| {
        let v = {
            let g = e.gfx()?;
            g.gl.viewport
        };
        let v = if v[2] > 0. && v[3] > 0. {
            v
        } else {
            let s = super::core::screen_size(e);
            [0., 0., s.x, s.y]
        };
        let fields = [
            ("m_XMin", Value::I32(v[0] as i32)),
            ("m_YMin", Value::I32(v[1] as i32)),
            ("m_Width", Value::I32(v[2] as i32)),
            ("m_Height", Value::I32(v[3] as i32)),
        ];
        let rect = super::physics::named(e, vm, "UnityEngine.RectInt", &fields)?;
        put(vm, &a[0], rect)?;
        Ok(None)
    });
    const RT: &str = "UnityEngine.UIElements.UIElementsRuntimeUtility";
    on(vm, e, RT, &["RegisterPlayerloopCallback"], 0, true, |e, _, _| {
        uir(e)?.overlay_callback = true;
        Ok(None)
    });
    on(vm, e, RT, &["UnregisterPlayerloopCallback"], 0, true, |e, _, _| {
        uir(e)?.overlay_callback = false;
        Ok(None)
    });
}
