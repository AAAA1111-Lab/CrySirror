// SPDX-License-Identifier: MPL-2.0
//! Unity 2019 scriptable pipeline ABI over the CPU cull model of the
//! 2018 experimental pipeline (`gather`, the shared draw/shadow paths).
//!
//! - `Camera.GetCullingParameters_Internal` fills the 0x620-byte native
//!   parameter image, including its fixed plane buffer, with the original
//!   defaults (KKS 7372B0: occlusion threshold -1, six portal culling
//!   jobs, unlimited visible lights, lights and probes requested).
//! - `Internal_Cull` writes a `CullingResults` of the cull handle and a
//!   domain-owned `CullingAllocationInfo` with the visible light and
//!   probe rows. The rows live until the render loop returns.
//! - Light/probe index maps and the compute-buffer fill follow 736F10:
//!   light indices, then probe indices; a short buffer logs an error.
//! - Draws, shadow draws, passes, stereo and OnRenderObject are recorded
//!   and replayed at Submit in call order, as the 2019 context does.
//! - No XR device exists, so no camera is stereo-enabled.
use super::{
    context::{self, Attachment, DrawRequest, Queued2019, RenderTypeKey},
    *,
};
use crate::native::math::{bool_arg, deref};
use crysirror_dotnet::clr::value::TypeHandle;

const CTX: &str = "UnityEngine.Rendering.ScriptableRenderContext";
const RESULTS: &str = "UnityEngine.Rendering.CullingResults";
const PARAMS: &str = "UnityEngine.Rendering.ScriptableCullingParameters";
const SPLIT: &str = "UnityEngine.Rendering.ShadowSplitData";

fn struct_type(vm: &Runtime, value: &Value) -> R<TypeHandle> {
    match deref(vm, value)? {
        Value::Struct(s) => Ok(s.ty.clone()),
        _ => Err(host("expected a value type")),
    }
}

/// Byte offset of instance field `name` in the native image of `ty`.
fn offset(vm: &mut Runtime, ty: &TypeHandle, name: &str) -> R<usize> {
    for f in vm.instance_fields(ty)? {
        if vm.assembly(f.assembly)?.field(f.token)?.name == name {
            return vm
                .field_native_offset(&f)?
                .ok_or_else(|| host(format!("{name} has no native offset")));
        }
    }
    Err(host(format!("missing native field {name}")))
}

fn native_size(vm: &mut Runtime, ty: &TypeHandle) -> R<usize> {
    let blank = vm.default_value(ty)?;
    Ok(vm.native_value_image(ty, &blank)?.len())
}

/// Normalized planes as consecutive `Plane { Vector3 normal; float d }`.
fn plane_bytes(planes: &[Vec4]) -> Vec<u8> {
    planes
        .iter()
        .flat_map(|p| {
            let n = p.truncate().length().max(f32::MIN_POSITIVE);
            (*p / n).to_array()
        })
        .flat_map(f32::to_ne_bytes)
        .collect()
}

fn read_planes(image: &[u8], at: usize, count: usize) -> R<Vec<Vec4>> {
    let bytes = image
        .get(at..at + count * 16)
        .ok_or_else(|| host("culling plane buffer"))?;
    Ok(bytes
        .chunks_exact(16)
        .map(|c| {
            let f = |i: usize| f32::from_ne_bytes(c[i * 4..i * 4 + 4].try_into().unwrap());
            Vec4::new(f(0), f(1), f(2), f(3))
        })
        .collect())
}

fn read_i32s(vm: &mut Runtime, ptr: isize, count: i32) -> R<Vec<i32>> {
    if count < 0 || (count > 0 && ptr == 0) {
        return Err(host("invalid native index array"));
    }
    let bytes = vm.read_native(ptr as usize, count as usize * 4)?;
    Ok(bytes
        .chunks_exact(4)
        .map(|c| i32::from_ne_bytes(c.try_into().unwrap()))
        .collect())
}

/// Guest storage for `bytes` registered with the render loop (0 if empty).
fn store(e: &Engine, vm: &mut Runtime, bytes: &[u8]) -> R<usize> {
    if bytes.is_empty() {
        return Ok(0);
    }
    let ptr = vm.allocate_domain_storage(bytes.len(), 16)?;
    vm.write_native(ptr, bytes)?;
    e.gfx()?.srp.native_2019.push(ptr);
    Ok(ptr)
}

fn culling_parameters(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    let ty = e.managed_type(vm, PARAMS)?;
    let size = native_size(vm, &ty)?;
    if usize::try_from(a[3].as_i32()?).ok() != Some(size) {
        return Err(host(format!(
            "managed ScriptableCullingParameters size {} differs from the player's {size}",
            a[3].as_i32()?
        )));
    }
    let cam = context::camera_id(e, &a[0])?;
    let v = camera::view(e, cam)?;
    let (view, proj) = (v.world_to_camera, v.projection);
    let vp = proj * view;
    if !vp.is_finite() || v.pixel[2] <= 0. || v.pixel[3] <= 0. {
        return Ok(boolean(false));
    }
    let inv = view.inverse();
    let pos = inv.w_axis.truncate();
    let ortho = proj.w_axis.w == 1.;
    let (f, _) = props::component_fields(e, cam)?;
    let near = f.float("near clip plane").unwrap_or(0.3) as f32;
    let far = f.float("far clip plane").unwrap_or(1000.) as f32;
    let position = e.layouts.new_vec3(vm, pos)?;
    let lod = {
        let fields = [
            ("m_IsOrthographic", Value::I32(ortho as i32)),
            ("m_CameraPosition", position.clone()),
            (
                "m_FieldOfView",
                Value::F32(f.float("field of view").unwrap_or(60.) as f32),
            ),
            (
                "m_OrthoSize",
                Value::F32(f.float("orthographic size").unwrap_or(5.) as f32),
            ),
            ("m_CameraPixelHeight", Value::I32(v.pixel[3] as i32)),
        ];
        named(e, vm, "UnityEngine.Rendering.LODParameters", &fields)
    }?;
    let properties = {
        let fields = [
            ("screenRect", e.layouts.new_rect(vm, v.pixel)?),
            ("viewDir", e.layouts.new_vec3(vm, -inv.z_axis.truncate())?),
            ("projectionNear", Value::F32(near)),
            ("projectionFar", Value::F32(far)),
            ("cameraNear", Value::F32(near)),
            ("cameraFar", Value::F32(far)),
            ("cameraAspect", Value::F32(v.pixel[2] / v.pixel[3])),
            ("cameraToWorld", matrix(e, vm, inv)?),
            ("actualWorldToClip", matrix(e, vm, vp)?),
            ("cameraClipToWorld", matrix(e, vm, vp.inverse())?),
            ("cameraWorldToClip", matrix(e, vm, vp)?),
            ("implicitProjection", matrix(e, vm, proj)?),
            ("worldToCamera", matrix(e, vm, view)?),
            ("up", e.layouts.new_vec3(vm, inv.y_axis.truncate())?),
            ("right", e.layouts.new_vec3(vm, inv.x_axis.truncate())?),
        ];
        named(e, vm, "UnityEngine.Rendering.CameraProperties", &fields)
    }?;
    let value = {
        let fields = [
            ("m_IsOrthographic", Value::I32(ortho as i32)),
            ("m_LODParameters", lod),
            ("m_CullingPlaneCount", Value::I32(6)),
            ("m_CullingMask", Value::I32(mask(&f, "m_CullingMask") as i32)),
            ("m_SceneMask", Value::I64(-1)),
            ("m_CullingMatrix", matrix(e, vm, vp)?),
            ("m_Origin", position),
            ("m_ShadowDistance", Value::F32(far)),
            ("m_CullingOptions", Value::I32(12)),
            ("m_ReflectionProbeSortingCriteria", Value::I32(0)),
            ("m_CameraProperties", properties),
            ("m_AccurateOcclusionThreshold", Value::F32(-1.)),
            ("m_MaximumPortalCullingJobs", Value::I32(6)),
            ("m_StereoViewMatrix", matrix(e, vm, view)?),
            ("m_StereoProjectionMatrix", matrix(e, vm, proj)?),
            ("m_maximumVisibleLights", Value::I32(-1)),
        ];
        // Win64 2019.1/2 omit the trailing maximumVisibleLights field.
        let count = if pulls_cameras(&e.unity_version) { fields.len() } else { fields.len() - 1 };
        named(e, vm, PARAMS, &fields[..count])
    }?;
    let mut image = vm.native_value_image(&ty, &value)?;
    let at = offset(vm, &ty, "m_CullingPlanes")?;
    let planes = plane_bytes(&frustum_planes(vp));
    image.get_mut(at..at + planes.len())
        .ok_or_else(|| host("SRP plane array exceeds managed struct"))?
        .copy_from_slice(&planes);
    let value = vm.native_value_from_image(&ty, &image)?;
    put(vm, &a[2], value)?;
    Ok(boolean(true))
}

/// VisibleLightFlags: 1 when a local light's range crosses the near plane,
/// 2 when it crosses the far plane.
fn light_flags(vp: Mat4, light: &Light) -> i32 {
    if light.kind == 1 {
        return 0;
    }
    let p = light.matrix.w_axis.truncate().extend(1.);
    let r = vp.row(3);
    let mut flags = 0;
    for (bit, plane) in [(1, r + vp.row(2)), (2, r - vp.row(2))] {
        let n = plane.truncate().length();
        if n > 0. && (plane.dot(p) / n).abs() < light.range {
            flags |= bit;
        }
    }
    flags
}

fn cull(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    context::valid_2019(e, vm, &a[1])?;
    let params = deref(vm, &a[0])?;
    let ty = struct_type(vm, &params)?;
    let image = vm.native_value_image(&ty, &params)?;
    let count = member(vm, &params, "m_CullingPlaneCount")?.as_i32()?;
    if !(0..=10).contains(&count) {
        return Err(host("culling plane count outside 0..=10"));
    }
    let at = offset(vm, &ty, "m_CullingPlanes")?;
    let planes = read_planes(&image, at, count as usize)?;
    let vp = e.layouts.mat4(vm, &member(vm, &params, "m_CullingMatrix")?)?;
    let origin = e.layouts.vec3(vm, &member(vm, &params, "m_Origin")?)?;
    let far = f32_arg(&member(vm, &params, "m_ShadowDistance")?)?;
    let layers = member(vm, &params, "m_CullingMask")?.as_i32()? as u32;
    let flags = member(vm, &params, "m_CullingOptions")?.as_i32()?;
    let cp = member(vm, &params, "m_CameraProperties")?;
    let camera = cull_camera(e, e.layouts.mat4(vm, &member(vm, &cp, "worldToCamera")?)?)?;
    let (light_rows, probe_rows, objects) = gather(e, vm, &planes, vp, layers, flags)?;

    let light_ty = e.managed_type(vm, "UnityEngine.Rendering.VisibleLight")?;
    let mut lights = Vec::new();
    for row in &light_rows {
        let value = {
            let fields = [
                ("m_LightType", Value::I32(row.light.kind)),
                ("m_FinalColor", e.layouts.new_color(vm, row.color)?),
                ("m_ScreenRect", e.layouts.new_rect(vm, row.rect)?),
                ("m_LocalToWorldMatrix", matrix(e, vm, row.light.matrix)?),
                ("m_Range", Value::F32(row.light.range)),
                ("m_SpotAngle", Value::F32(row.light.angle)),
                ("m_InstanceId", Value::I32(row.id)),
                ("m_Flags", Value::I32(light_flags(vp, &row.light))),
            ];
            named(e, vm, "UnityEngine.Rendering.VisibleLight", &fields)
        }?;
        lights.extend(vm.native_value_image(&light_ty, &value)?);
    }
    let probe_ty = e.managed_type(vm, "UnityEngine.Rendering.VisibleReflectionProbe")?;
    let mut probes = Vec::new();
    for row in &probe_rows {
        let value = {
            let fields = [
                (
                    "m_Bounds",
                    mesh::bounds_value(e, vm, row.probe.center, row.probe.extents)?,
                ),
                ("m_LocalToWorldMatrix", matrix(e, vm, row.matrix)?),
                ("m_HdrData", vector(e, vm, Vec4::new(row.intensity, 1., 0., 0.))?),
                ("m_Center", e.layouts.new_vec3(vm, row.probe.center)?),
                ("m_BlendDistance", Value::F32(row.blend)),
                ("m_Importance", Value::I32(row.probe.importance)),
                ("m_BoxProjection", Value::I32(row.box_projection as i32)),
                ("m_InstanceId", Value::I32(row.id)),
                ("m_TextureId", Value::I32(row.texture)),
            ];
            named(e, vm, "UnityEngine.Rendering.VisibleReflectionProbe", &fields)
        }?;
        probes.extend(vm.native_value_image(&probe_ty, &value)?);
    }
    let lights_ptr = store(e, vm, &lights)?;
    let probes_ptr = store(e, vm, &probes)?;
    // CullingAllocationInfo: three row pointers, then the three counts.
    let mut info = Vec::with_capacity(40);
    for p in [lights_ptr, 0, probes_ptr] {
        info.extend((p as u64).to_ne_bytes());
    }
    for n in [light_rows.len() as i32, 0, probe_rows.len() as i32, 0] {
        info.extend(n.to_ne_bytes());
    }
    let owner = store(e, vm, &info)?;
    let key = e.gfx()?.srp.insert(Cull {
        camera,
        vp,
        origin,
        far,
        map: (0..light_rows.len() as i32).collect(),
        lights: light_rows.into_iter().map(|r| r.light).collect(),
        probe_map: (0..probe_rows.len() as i32).collect(),
        probes: probe_rows.into_iter().map(|r| r.probe).collect(),
        objects,
    })?;
    let mut results = (key as i64).to_ne_bytes().to_vec();
    results.extend((owner as u64).to_ne_bytes());
    vm.write_native(a[2].as_native_int()? as usize, &results)?;
    Ok(None)
}

fn with_cull<T>(e: &Engine, a: &[Value], f: impl FnOnce(&Cull) -> T) -> R<T> {
    let g = e.gfx()?;
    Ok(f(g.srp.get(a[0].as_native_int()?)?))
}

fn write_split(e: &Engine, vm: &mut Runtime, out: &Value, view: Mat4, proj: Mat4, sphere: Vec4) -> R<()> {
    let ty = e.managed_type(vm, SPLIT)?;
    let value = {
        let fields = [
            ("m_CullingPlaneCount", Value::I32(6)),
            ("m_CullingSphere", vector(e, vm, sphere)?),
            ("m_ShadowCascadeBlendCullingFactor", Value::F32(1.)),
        ];
        let count = if e.unity_version.starts_with("2019.1.") { 2 } else { 3 };
        named(e, vm, SPLIT, &fields[..count])
    }?;
    let mut image = vm.native_value_image(&ty, &value)?;
    let at = offset(vm, &ty, "m_CullingPlanes")?;
    let planes = plane_bytes(&frustum_planes(proj * view));
    image.get_mut(at..at + planes.len())
        .ok_or_else(|| host("SRP plane array exceeds managed struct"))?
        .copy_from_slice(&planes);
    let value = vm.native_value_from_image(&ty, &image)?;
    put(vm, out, value)
}

fn render_target(vm: &Runtime, rti: &Value) -> R<Option<i32>> {
    // BuiltinRenderTextureType: RenderTexture -2, None 0, CameraTarget 2.
    match member(vm, rti, "m_Type")?.as_i32()? {
        -2 => Ok(Some(member(vm, rti, "m_InstanceID")?.as_i32()?)),
        0 | 2 => Ok(None),
        t => Err(host(format!("SRP attachment target type {t} is not a render texture"))),
    }
}

fn queue(e: &Engine, vm: &Runtime, ctx: &Value, command: Queued2019) -> R<Option<Value>> {
    context::valid_2019(e, vm, ctx)?;
    e.gfx()?.srp.pending_2019.push(command);
    Ok(None)
}

fn queue_raw(e: &Engine, ctx: &Value, command: Queued2019) -> R<Option<Value>> {
    context::validate(e, ctx.as_native_int()?)?;
    e.gfx()?.srp.pending_2019.push(command);
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        "UnityEngine.Camera",
        &["GetCullingParameters_Internal"],
        4,
        true,
        culling_parameters,
    );
    on(vm, e, CTX, &["Internal_Cull_Injected"], 3, true, cull);

    // ---- CullingResults ----
    on(vm, e, RESULTS, &["GetLightIndexCount"], 1, true, |e, _, a| {
        Ok(Some(Value::I32(with_cull(e, a, |c| c.indices().len())? as i32)))
    });
    on(vm, e, RESULTS, &["GetReflectionProbeIndexCount"], 1, true, |e, _, a| {
        Ok(Some(Value::I32(with_cull(e, a, |c| c.probe_indices().len())? as i32)))
    });
    on(vm, e, RESULTS, &["GetLightIndexMapSize"], 1, true, |e, _, a| {
        Ok(Some(Value::I32(with_cull(e, a, |c| c.map.len())? as i32)))
    });
    on(
        vm,
        e,
        RESULTS,
        &["GetReflectionProbeIndexMapSize"],
        1,
        true,
        |e, _, a| Ok(Some(Value::I32(with_cull(e, a, |c| c.probe_map.len())? as i32))),
    );
    for (name, probes) in [("FillLightIndexMap", false), ("FillReflectionProbeIndexMap", true)] {
        on(vm, e, RESULTS, &[name], 3, true, move |e, vm, a| {
            let map = with_cull(e, a, |c| if probes { c.probe_map.clone() } else { c.map.clone() })?;
            if a[2].as_i32()? < map.len() as i32 {
                return Err(host("index map buffer is shorter than the visible count"));
            }
            let bytes = map.iter().flat_map(|i| i.to_ne_bytes()).collect::<Vec<_>>();
            vm.write_native(a[1].as_native_int()? as usize, &bytes)?;
            Ok(None)
        });
    }
    for (name, probes) in [("SetLightIndexMap", false), ("SetReflectionProbeIndexMap", true)] {
        on(vm, e, RESULTS, &[name], 3, true, move |e, vm, a| {
            let map = read_i32s(vm, a[1].as_native_int()?, a[2].as_i32()?)?;
            let mut g = e.gfx()?;
            let c = g
                .srp
                .culls
                .get_mut(&a[0].as_native_int()?)
                .ok_or_else(|| host("expired CullingResults"))?;
            if probes { c.remap_probes(map) } else { c.remap(map) }?;
            Ok(None)
        });
    }
    on(
        vm,
        e,
        RESULTS,
        &["FillLightAndReflectionProbeIndices"],
        2,
        true,
        |e, vm, a| {
            const SHORT: &str = "FillLightAndReflectionProbeIndices Compute buffer size must be big enough to hold the full light and reflection probe index count.";
            let indices = with_cull(e, a, |c| [c.indices(), c.probe_indices()].concat())?;
            if a[1].is_null() || compute::fill_indices(e, vm, &a[1], &indices).is_err() {
                e.warn(format!("Debug.Error: {SHORT}"));
            }
            Ok(None)
        },
    );
    on(vm, e, RESULTS, &["GetShadowCasterBounds"], 3, true, |e, vm, a| {
        let bounds = with_cull(e, a, |c| c.caster_bounds(a[1].as_i32().unwrap_or(-1) as usize))?;
        let (c, b) = bounds.unwrap_or_default();
        let value = mesh::bounds_value(e, vm, c, b)?;
        put(vm, &a[2], value)?;
        Ok(boolean(bounds.is_some()))
    });
    for (name, arity, kind) in [
        ("ComputePointShadowMatricesAndCullingPrimitives", 7, 2),
        ("ComputeSpotShadowMatricesAndCullingPrimitives", 5, 0),
        ("ComputeDirectionalShadowMatricesAndCullingPrimitives_Injected", 10, 1),
    ] {
        on(vm, e, RESULTS, &[name], arity, true, move |e, vm, a| {
            let Some((view, proj, sphere)) = shadows::matrices(e, vm, a, kind)? else {
                return Ok(boolean(false));
            };
            let at = a.len() - 3;
            e.layouts.put_mat4(vm, &a[at], view)?;
            e.layouts.put_mat4(vm, &a[at + 1], proj)?;
            write_split(e, vm, &a[at + 2], view, proj, sphere)?;
            Ok(boolean(true))
        });
    }

    // ---- ScriptableRenderContext ----
    on(vm, e, CTX, &["InitializeSortSettings"], 2, true, |e, vm, a| {
        let cam = context::camera_id(e, &a[0])?;
        let v = camera::view(e, cam)?;
        let vp = v.projection * v.world_to_camera;
        let ortho = v.projection.w_axis.w == 1.;
        let position = e.layouts.new_vec3(vm, v.world_to_camera.inverse().w_axis.truncate())?;
        let fields = [
            ("m_WorldToCameraMatrix", matrix(e, vm, v.world_to_camera)?),
            ("m_CameraPosition", position),
            ("m_CustomAxis", e.layouts.new_vec3(vm, Vec3::Z)?),
            ("m_DistanceMetric", Value::I32(ortho as i32)),
            ("m_PreviousVPMatrix", matrix(e, vm, vp)?),
            ("m_NonJitteredVPMatrix", matrix(e, vm, vp)?),
        ];
        put_fields(vm, &a[1], &fields)?;
        Ok(None)
    });
    on(vm, e, CTX, &["DrawRenderers_Internal_Injected"], 7, true, |e, vm, a| {
        let drawing = deref(vm, &a[2])?;
        let filtering = deref(vm, &a[3])?;
        let sort = member(vm, &drawing, "m_SortingSettings")?;
        let range = member(vm, &filtering, "m_RenderQueueRange")?;
        let count = a[6].as_i32()?;
        let mut states = BTreeMap::new();
        if count > 0 {
            let ty = e.managed_type(vm, "UnityEngine.Rendering.RenderStateBlock")?;
            let size = native_size(vm, &ty)?;
            let types = if a[4].as_native_int()? == 0 {
                vec![0; count as usize]
            } else {
                read_i32s(vm, a[4].as_native_int()?, count)?
            };
            let base = a[5].as_native_int()? as usize;
            for (i, key) in types.into_iter().enumerate() {
                let bytes = vm.read_native(base + i * size, size)?;
                let block = vm.native_value_from_image(&ty, &bytes)?;
                states.insert(key, context::state(vm, &block)?);
            }
        }
        let request = DrawRequest {
            handle: a[1].as_native_int()?,
            flags: member(vm, &sort, "m_Criteria")?.as_i32()?,
            origin: e.layouts.vec3(vm, &member(vm, &sort, "m_CameraPosition")?)?,
            queues: (
                member(vm, &range, "m_LowerBound")?.as_i32()?,
                member(vm, &range, "m_UpperBound")?.as_i32()?,
            ),
            layers: member(vm, &filtering, "m_LayerMask")?.as_i32()?,
            render_mask: member(vm, &filtering, "m_RenderingLayerMask")?.as_i32()?,
            override_id: member(vm, &drawing, "m_OverrideMaterialInstanceId")?.as_i32()?,
            states,
            keyed: RenderTypeKey::Tag,
        };
        e.gfx()?.srp.get(request.handle)?;
        queue(e, vm, &a[0], Queued2019::Draw(request))
    });
    on(vm, e, CTX, &["DrawShadows_Internal_Injected"], 2, true, |e, vm, a| {
        let ty = e.managed_type(vm, "UnityEngine.Rendering.ShadowDrawingSettings")?;
        let settings = vm.native_typed_read(a[1].as_native_int()? as usize, &ty)?;
        let results = member(vm, &settings, "m_CullingResults")?;
        let key = member(vm, &results, "ptr")?.as_native_int()?;
        let light = member(vm, &settings, "m_LightIndex")?.as_i32()?;
        e.gfx()?.srp.get(key)?;
        queue(e, vm, &a[0], Queued2019::Shadows(key, light.max(0) as usize))
    });
    on(vm, e, CTX, &["BeginRenderPass_Internal"], 7, true, |e, vm, a| {
        let ty = e.managed_type(vm, "UnityEngine.Rendering.AttachmentDescriptor")?;
        let size = native_size(vm, &ty)?;
        let count = a[5].as_i32()?;
        if count < 0 || (count > 0 && a[4].as_native_int()? == 0) {
            return Err(host("invalid attachment array"));
        }
        let mut attachments = Vec::new();
        for i in 0..count as usize {
            let bytes = vm.read_native(a[4].as_native_int()? as usize + i * size, size)?;
            let d = vm.native_value_from_image(&ty, &bytes)?;
            attachments.push(Attachment {
                load: member(vm, &d, "m_LoadAction")?.as_i32()?,
                store: member(vm, &d, "m_StoreAction")?.as_i32()?,
                target: render_target(vm, &member(vm, &d, "m_LoadStoreTarget")?)?,
                resolve: render_target(vm, &member(vm, &d, "m_ResolveTarget")?)?,
                clear: e.layouts.color(vm, &member(vm, &d, "m_ClearColor")?)?,
                depth: f32_arg(&member(vm, &d, "m_ClearDepth")?)?,
            });
        }
        let depth = usize::try_from(a[6].as_i32()?).ok();
        let size = [a[1].as_i32()?, a[2].as_i32()?, a[3].as_i32()?];
        queue_raw(e, &a[0], Queued2019::BeginPass(size, attachments, depth))
    });
    on(vm, e, CTX, &["BeginSubPass_Internal"], 6, true, |e, vm, a| {
        let colors = read_i32s(vm, a[1].as_native_int()?, a[2].as_i32()?)?;
        let inputs = read_i32s(vm, a[3].as_native_int()?, a[4].as_i32()?)?;
        queue_raw(e, &a[0], Queued2019::SubPass(colors, inputs, bool_arg(&a[5])?))
    });
    on(vm, e, CTX, &["EndSubPass_Internal"], 1, true, |e, _, a| {
        queue_raw(e, &a[0], Queued2019::EndSubPass)
    });
    on(vm, e, CTX, &["EndRenderPass_Internal"], 1, true, |e, _, a| {
        queue_raw(e, &a[0], Queued2019::EndPass)
    });
    let first = e.unity_version.starts_with("2019.1.");
    for (name, arity, op) in [
        ("StartMultiEye_Internal_Injected", if first { 2 } else { 3 }, "StartMultiEye_Internal"),
        ("StopMultiEye_Internal_Injected", 2, "StopMultiEye_Internal"),
        ("StereoEndRender_Internal_Injected", if first { 2 } else { 4 }, "StereoEndRender_Internal"),
    ] {
        on(vm, e, CTX, &[name], arity, true, move |e, vm, a| {
            let cam = context::camera_id(e, &a[1])?;
            queue(e, vm, &a[0], Queued2019::Stereo(op, cam))
        });
    }
    on(
        vm,
        e,
        CTX,
        &["InvokeOnRenderObjectCallback_Internal_Injected"],
        1,
        true,
        |e, vm, a| queue(e, vm, &a[0], Queued2019::RenderObject),
    );
}

#[test]
#[ignore = "requires installed KKS 2019.4.9f1 CoreModule"]
fn installed_kks_2019_cull_writes_native_rows_through_original_wrappers() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use crysirror_dotnet::clr::value::ManagedByRef;
    let dir = std::path::PathBuf::from(std::env::var("UNITY_MODULES_2019")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(dir.join("mscorlib.dll"))?)?;
    let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let version = std::env::var("SRP_TEST_VERSION").unwrap_or_else(|_| "2019.4.9f1".into());
    let e = session::empty_engine(&version, [640, 480]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Cull2019", "Cull2019.unity", 0);
    e.world()?.active_scene = scene;
    let camera_type = e.managed_type(&vm, "UnityEngine.Camera")?;
    let go = bind::core::create_game_object(&e, &mut vm, None, "camera", false)?;
    let cam = bind::core::add_component(&e, &mut vm, go, &camera_type)?;
    let light_type = e.managed_type(&vm, "UnityEngine.Light")?;
    let go = bind::core::create_game_object(&e, &mut vm, None, "light", false)?;
    let light = bind::core::add_component(&e, &mut vm, go, &light_type)?;
    props::update_fields(&e, light, |f| {
        props::set_field(f, "m_Type", crate::managed::Value::Int(2));
        props::set_field(f, "m_Range", crate::managed::Value::Float(12.5));
    })?;

    // Original managed Camera wrapper -> GetCullingParameters_Internal.
    let params_type = e.managed_type(&vm, PARAMS)?;
    let blank = vm.default_value(&params_type)?;
    let params = vm.box_value(blank, &params_type)?.as_object()?;
    let _params_root = vm.root(params)?;
    let wrapper = e.world()?.wrapper(cam)?;
    let try_get = vm.find_method(core, "UnityEngine.Camera", "TryGetCullingParameters", 1)?;
    let ok = vm.invoke(try_get, &[wrapper, Value::ByRef(ManagedByRef::Boxed(params))])?;
    assert_eq!(ok, Some(Value::I32(1)));
    let filled = vm.read_byref(&ManagedByRef::Boxed(params))?;
    assert_eq!(member(&vm, &filled, "m_CullingPlaneCount")?, Value::I32(6));
    assert_eq!(member(&vm, &filled, "m_CullingOptions")?, Value::I32(12));
    assert_eq!(member(&vm, &filled, "m_MaximumPortalCullingJobs")?, Value::I32(6));
    assert_eq!(member(&vm, &filled, "m_AccurateOcclusionThreshold")?, Value::F32(-1.));
    let read_plane = vm.find_method(core, PARAMS, "GetCullingPlane", 1)?;
    let near = vm.invoke(read_plane.clone(), &[Value::ByRef(ManagedByRef::Boxed(params)), Value::I32(0)])?.unwrap();
    let normal = member(&vm, &near, "m_Normal")?;
    let normal = e.layouts.vec3(&mut vm, &normal)?;
    assert!((normal.length() - 1.).abs() < 1e-4, "planes are normalized: {normal:?}");

    // Exercise both the mcs pinned-byte& and Roslyn conv.u paths with
    // a nonzero byte offset. Restore the frustum before the actual cull.
    let write_plane = vm.find_method(core, PARAMS, "SetCullingPlane", 2)?;
    let ptr = Value::ByRef(ManagedByRef::Boxed(params));
    let last = vm.invoke(read_plane.clone(), &[ptr.clone(), Value::I32(5)])?.unwrap();
    assert_ne!(last, near);
    vm.invoke(write_plane.clone(), &[ptr.clone(), Value::I32(5), near.clone()])?;
    assert_eq!(vm.invoke(read_plane.clone(), &[ptr.clone(), Value::I32(5)])?, Some(near.clone()));
    vm.invoke(write_plane, &[ptr.clone(), Value::I32(5), last])?;
    assert_eq!(vm.invoke(read_plane, &[ptr, Value::I32(0)])?, Some(near));

    // Original managed context wrapper -> Internal_Cull_Injected.
    let epoch = {
        let mut g = e.gfx()?;
        g.srp.epoch += 1;
        g.srp.running = true;
        g.srp.cameras_2019 = vec![cam];
        g.srp.epoch
    };
    let context = named(&e, &mut vm, CTX, &[("m_Ptr", Value::NativeInt(epoch))])?;
    let context_type = e.managed_type(&vm, CTX)?;
    let context = vm.box_value(context, &context_type)?.as_object()?;
    let _context_root = vm.root(context)?;
    let cull = vm.find_method(core, CTX, "Cull", 1)?;
    let results = vm
        .invoke(cull, &[Value::ByRef(ManagedByRef::Boxed(context)), Value::ByRef(ManagedByRef::Boxed(params))])?
        .unwrap();
    let info = member(&vm, &results, "m_AllocationInfo")?.as_native_int()? as usize;
    let lights = usize::from_ne_bytes(vm.read_native(info, 8)?.try_into().unwrap());
    assert_eq!(i32::from_ne_bytes(vm.read_native(info + 24, 4)?.try_into().unwrap()), 1);
    // VisibleLight is 116 bytes: m_Range at 100, m_InstanceId at 108.
    let row = vm.read_native(lights, 116)?;
    assert_eq!(f32::from_ne_bytes(row[100..104].try_into().unwrap()), 12.5);
    assert_eq!(i32::from_ne_bytes(row[108..112].try_into().unwrap()), light);
    assert_eq!(i32::from_ne_bytes(row[112..116].try_into().unwrap()) & 1, 1, "the light range crosses the near plane");

    let results_type = e.managed_type(&vm, RESULTS)?;
    let boxed = vm.box_value(results.clone(), &results_type)?.as_object()?;
    let _results_root = vm.root(boxed)?;
    let count = vm.find_method(core, RESULTS, "get_lightIndexCount", 0)?;
    assert_eq!(vm.invoke(count, &[Value::ByRef(ManagedByRef::Boxed(boxed))])?, Some(Value::I32(0)), "no renderer receives the light");
    let ptr = member(&vm, &results, "ptr")?;
    assert_eq!(vm.invoke_static(core, RESULTS, "GetLightIndexMapSize", &[ptr])?, Some(Value::I32(1)));

    // Rows belong to the render loop and are released with it.
    let rows = std::mem::take(&mut e.gfx()?.srp.native_2019);
    for ptr in rows {
        vm.release_domain_storage(ptr)?;
    }
    assert!(vm.read_native(lights, 4).is_err());
    e.gfx()?.srp.running = false;
    Ok(())
}
