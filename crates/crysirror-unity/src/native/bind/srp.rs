// SPDX-License-Identifier: MPL-2.0
//! 2018.2 experimental scriptable pipeline. A render-loop epoch owns culls,
//! mutable light maps, attachments and the submitted camera draw order.
mod context;
mod shadows;
use super::{
    auto, camera, commandbuffer, compute,
    culling::frustum_planes,
    extras::put_fields,
    graphics, material, mesh, on,
    physics::{member, named},
    props, renderer, rendertexture,
};
use crate::native::{
    Engine, R, Shared, anyhow_err, host,
    math::{boolean, f32_arg, put},
    render::static_world,
    world::Kind,
};
use crysirror_dotnet::clr::{Runtime, Value};
use glam::{Mat4, Vec3, Vec4};
use std::collections::{BTreeMap, BTreeSet};
const CULL: &str = "UnityEngine.Experimental.Rendering.CullResults";
const CTX: &str = "UnityEngine.Experimental.Rendering.ScriptableRenderContext";
const MAN: &str = "UnityEngine.Experimental.Rendering.RenderPipelineManager";
#[derive(Default)]
pub(crate) struct Pipeline {
    epoch: isize,
    pub(crate) active: bool,
    running: bool,
    serial: isize,
    shadow: Option<(isize, usize, Mat4, Vec4)>,
    culls: BTreeMap<isize, Cull>,
    draws: context::Commands,
    pub(crate) submitted: context::Commands,
    pass: Option<context::Pass>,
    stereo: Option<i32>,
    camera: Option<i32>,
}
struct Cull {
    camera: i32,
    vp: Mat4,
    origin: Vec3,
    far: f32,
    lights: Vec<Light>,
    objects: Vec<Item>,
    map: Vec<i32>,
}
#[derive(Clone, Copy)]
struct Light {
    kind: i32,
    matrix: Mat4,
    range: f32,
    angle: f32,
    near: f32,
    mask: u32,
}
struct Item {
    id: i32,
    center: Vec3,
    extents: Vec3,
    layer: i32,
    render_mask: i32,
    queue: i32,
    casts: bool,
    lights: Vec<usize>,
}
impl Cull {
    fn indices(&self) -> Vec<i32> {
        self.objects
            .iter()
            .flat_map(|o| o.lights.iter().map(|&i| self.map[i]).filter(|i| *i >= 0))
            .collect()
    }
    fn remap(&mut self, map: Vec<i32>) -> R<()> {
        if map.len() != self.lights.len() || map.iter().any(|&n| n < -1) {
            return Err(host("invalid SRP light index map"));
        }
        self.map = map;
        Ok(())
    }
}
impl Pipeline {
    fn get(&self, id: isize) -> R<&Cull> {
        self.culls
            .get(&id)
            .ok_or_else(|| host("expired CullResults"))
    }
    fn insert(&mut self, c: Cull) -> R<isize> {
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or_else(|| host("cull handle overflow"))?;
        self.culls.insert(self.serial, c);
        Ok(self.serial)
    }
}
pub(crate) fn run(e: &Engine, vm: &mut Runtime) -> R<()> {
    if !e.unity_version.starts_with("2018.2.") {
        return Ok(());
    }
    let (f, file) = auto::static_fields(e, "UnityEngine.Rendering.GraphicsSettings")?;
    let ptr = f.pptr("m_CustomRenderPipeline").filter(|p| !p.is_null());
    if ptr.is_none() {
        let mut g = e.gfx()?;
        if g.srp.active {
            g.srp.active = false;
            g.srp.submitted = Default::default();
            g.srp.culls.clear();
        }
        return Ok(());
    }
    let pipe = props::resolve_pointer(e, vm, file, ptr)?;
    if pipe.is_null() {
        return Err(host("unresolved custom render pipeline"));
    }
    let cameras = camera::cameras(e)?;
    let ty = e.managed_type(vm, "UnityEngine.Camera")?;
    let objs = {
        let w = e.world()?;
        cameras
            .iter()
            .map(|&id| w.wrapper(id))
            .collect::<R<Vec<_>>>()?
    };
    let array = vm.new_array(ty, objs)?;
    let module = e.managed_type(vm, MAN)?.assembly;
    let epoch = {
        let mut g = e.gfx()?;
        let p = &mut g.srp;
        if p.running {
            return Err(host("recursive scriptable render loop"));
        }
        p.epoch = p
            .epoch
            .checked_add(1)
            .ok_or_else(|| host("render context overflow"))?;
        p.running = true;
        p.active = true;
        p.camera = None;
        p.culls.clear();
        p.draws = Default::default();
        p.submitted = Default::default();
        p.epoch
    };
    let result = vm.invoke_static(
        module,
        MAN,
        "DoRenderLoop_Internal",
        &[pipe, Value::Object(array), Value::NativeInt(epoch)],
    );
    let mut g = e.gfx()?;
    let p = &mut g.srp;
    p.running = false;
    p.culls.clear();
    p.stereo = None;
    let pass = p.pass.take();
    drop(g);
    if let Some(pass) = pass {
        rendertexture::bind_target(e, pass.previous)?;
        return Err(host("SRP render pass left open"));
    }
    result?;
    Ok(())
}
fn matrix(e: &Engine, vm: &mut Runtime, m: Mat4) -> R<Value> {
    e.layouts
        .make(vm, "UnityEngine.Matrix4x4", &m.to_cols_array())
}
fn vector(e: &Engine, vm: &mut Runtime, v: Vec4) -> R<Value> {
    e.layouts.make(vm, "UnityEngine.Vector4", &v.to_array())
}
fn test(planes: &[Vec4], c: Vec3, b: Vec3) -> bool {
    planes
        .iter()
        .all(|v| v.dot(c.extend(1.)) + v.truncate().abs().dot(b) >= 0.)
}
fn mask(f: &crate::managed::Fields, name: &str) -> u32 {
    f.fields(name)
        .and_then(|m| m.int("m_Bits"))
        .or_else(|| f.int(name))
        .unwrap_or(-1) as u32
}
fn parameters(e: &Engine, vm: &mut Runtime, a: &[Value], sort: bool) -> R<Option<Value>> {
    let cam = e.world()?.id(&a[0])?;
    let v = camera::view(e, cam)?;
    let view = v.world_to_camera;
    let proj = v.projection;
    let vp = proj * view;
    let inv = view.inverse();
    let pos = inv.w_axis.truncate();
    let ortho = proj.w_axis.w == 1.;
    let wtc = matrix(e, vm, view)?;
    let w2p = matrix(e, vm, vp)?;
    let position = e.layouts.new_vec3(vm, pos)?;
    if sort {
        put_fields(
            vm,
            &a[1],
            &[
                ("worldToCameraMatrix", wtc),
                ("cameraPosition", position),
                ("_sortOrthographic", Value::I32(ortho as i32)),
                ("_nonJitteredVPMatrix", w2p),
            ],
        )?;
        return Ok(None);
    }
    if a[3].as_i32()? <= 0 || !vp.is_finite() || v.pixel[2] <= 0. || v.pixel[3] <= 0. {
        return Ok(boolean(false));
    }
    let stereo = a[1].as_i32()? != 0;
    let (f, _) = props::component_fields(e, cam)?;
    let near = f.float("near clip plane").unwrap_or(0.3) as f32;
    let far = f.float("far clip plane").unwrap_or(1000.) as f32;
    let lod_fields = [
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
    let lod = named(
        e,
        vm,
        "UnityEngine.Experimental.Rendering.LODParameters",
        &lod_fields,
    )?;
    let fields = [
        ("screenRect", e.layouts.new_rect(vm, v.pixel)?),
        ("viewDir", e.layouts.new_vec3(vm, -inv.z_axis.truncate())?),
        ("cameraNear", Value::F32(near)),
        ("cameraFar", Value::F32(far)),
        ("projectionNear", Value::F32(near)),
        ("projectionFar", Value::F32(far)),
        ("cameraAspect", Value::F32(v.pixel[2] / v.pixel[3])),
        ("worldToCamera", wtc.clone()),
        ("cameraToWorld", matrix(e, vm, inv)?),
        ("actualWorldToClip", w2p.clone()),
        ("cameraWorldToClip", w2p.clone()),
        ("cameraClipToWorld", matrix(e, vm, vp.inverse())?),
        ("implicitProjection", matrix(e, vm, proj)?),
        ("right", e.layouts.new_vec3(vm, inv.x_axis.truncate())?),
        ("up", e.layouts.new_vec3(vm, inv.y_axis.truncate())?),
    ];
    let cp = named(
        e,
        vm,
        "UnityEngine.Experimental.Rendering.CameraProperties",
        &fields,
    )?;
    let stereo_proj = matrix(e, vm, proj)?;
    put_fields(
        vm,
        &a[2],
        &[
            ("m_IsOrthographic", Value::I32(ortho as i32)),
            ("m_LodParameters", lod),
            ("m_CameraProperties", cp),
            ("m_Position", position),
            ("m_CullingMatrix", w2p),
            ("m_CullingPlaneCount", Value::I32(6)),
            (
                "m_CullingMask",
                Value::I32(mask(&f, "m_CullingMask") as i32),
            ),
            ("m_SceneMask", Value::I64(-1)),
            ("m_shadowDistance", Value::F32(far)),
            (
                "m_CullingFlags",
                Value::I32(12 | if stereo { 16 } else { 0 }),
            ),
            ("cullStereoView", wtc),
            ("cullStereoProj", stereo_proj),
        ],
    )?;
    Ok(boolean(true))
}
fn transform(e: &Engine, id: i32) -> R<Mat4> {
    let w = e.world()?;
    let tr = w.transform_of(w.owner(id)?)?;
    w.world_matrix(tr)
}
fn visible(e: &Engine, class: i32, layers: u32) -> R<Vec<i32>> {
    let w = e.world()?;
    Ok(w.component_ids(class)
        .iter()
        .copied()
        .filter(|&id| {
            let Ok(obj) = w.obj(id) else { return false };
            let Kind::Component(c) = &obj.kind else {
                return false;
            };
            c.enabled
                && w.active_in_hierarchy(c.go)
                && w.go(c.go).is_ok_and(|go| {
                    go.scene != crate::native::loader::ASSET_SCENE
                        && layers & (1u32.wrapping_shl(go.layer as u32)) != 0
                })
        })
        .collect())
}
fn cull(e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
    let params = &a[0];
    let out = &a[2];
    let vp = e
        .layouts
        .mat4(vm, &member(vm, params, "m_CullingMatrix")?)?;
    let origin = e.layouts.vec3(vm, &member(vm, params, "m_Position")?)?;
    let far = f32_arg(&member(vm, params, "m_shadowDistance")?)?;
    let layers = member(vm, params, "m_CullingMask")?.as_i32()? as u32;
    let flags = member(vm, params, "m_CullingFlags")?.as_i32()?;
    let planes = frustum_planes(vp);
    let n = member(vm, params, "m_CullingPlaneCount")?.as_i32()?;
    if !(0..=6).contains(&n) {
        return Err(host("custom SRP frusta require explicit plane storage"));
    }
    let planes = &planes[..n as usize];
    let cp = member(vm, params, "m_CameraProperties")?;
    let view = e.layouts.mat4(vm, &member(vm, &cp, "worldToCamera")?)?;
    let cameras = camera::cameras(e)?;
    let camera = cameras
        .into_iter()
        .find(|&id| camera::view(e, id).is_ok_and(|v| v.world_to_camera.abs_diff_eq(view, 1e-5)))
        .ok_or_else(|| host("no active camera for cull"))?;
    let mut lights = vec![];
    let mut vl = vec![];
    let mut probes = vec![];
    if flags & 4 != 0 {
        for id in visible(e, 108, layers)? {
            let (f, _) = props::component_fields(e, id)?;
            let kind = f.int("m_Type").unwrap_or(2) as i32;
            let matrix_w = transform(e, id)?;
            let range = f.float("m_Range").unwrap_or(10.) as f32;
            let pos = matrix_w.w_axis.truncate();
            if kind != 1 && !test(planes, pos, Vec3::splat(range)) {
                continue;
            }
            let angle = f.float("m_SpotAngle").unwrap_or(30.) as f32;
            let mut color = [1.; 4];
            if let Some(c) = f.components("m_Color") {
                for (v, a) in color.iter_mut().zip(c) {
                    *v = a
                }
            }
            for c in &mut color[..3] {
                *c *= f.float("m_Intensity").unwrap_or(1.) as f32
            }
            let q = vp * pos.extend(1.);
            let rect = if kind == 1 || q.w.abs() <= range {
                [0., 0., 1., 1.]
            } else {
                let r = (range / q.w.abs()).min(1.);
                let c = q.truncate() / q.w * 0.5 + Vec3::splat(0.5);
                [
                    (c.x - r).max(0.),
                    (c.y - r).max(0.),
                    (c.x + r).min(1.) - (c.x - r).max(0.),
                    (c.y + r).min(1.) - (c.y - r).max(0.),
                ]
            };
            let fields = [
                ("instanceId", Value::I32(id)),
                ("lightType", Value::I32(kind)),
                ("finalColor", e.layouts.new_color(vm, color)?),
                ("range", Value::F32(range)),
                ("spotAngle", Value::F32(angle)),
                ("screenRect", e.layouts.new_rect(vm, rect)?),
                ("localToWorld", matrix(e, vm, matrix_w)?),
            ];
            vl.push(named(
                e,
                vm,
                "UnityEngine.Experimental.Rendering.VisibleLight",
                &fields,
            )?);
            lights.push(Light {
                kind,
                matrix: matrix_w,
                range,
                angle,
                near: f.float("m_ShadowNearPlane").unwrap_or(0.2) as f32,
                mask: mask(&f, "m_CullingMask"),
            });
        }
    }
    if flags & 8 != 0 {
        for id in visible(e, 215, layers)? {
            let (f, _) = props::component_fields(e, id)?;
            let m = transform(e, id)?;
            let center = m.transform_point3(
                f.components("m_BoxOffset")
                    .filter(|c| c.len() == 3)
                    .map_or(Vec3::ZERO, |c| Vec3::from_slice(&c)),
            );
            let ext = f
                .components("m_BoxSize")
                .filter(|c| c.len() == 3)
                .map_or(Vec3::splat(5.), |c| Vec3::from_slice(&c) * 0.5);
            if !test(planes, center, ext) {
                continue;
            }
            let tex = props::object_id(e, vm, id, "m_CustomBakedTexture")?
                .or(props::object_id(e, vm, id, "m_BakedTexture")?)
                .unwrap_or(0);
            let fields = [
                ("instanceId", Value::I32(id)),
                ("textureId", Value::I32(tex)),
                ("center", e.layouts.new_vec3(vm, center)?),
                ("bounds", mesh::bounds_value(e, vm, center, ext)?),
                ("localToWorld", matrix(e, vm, m)?),
                (
                    "importance",
                    Value::I32(f.int("m_Importance").unwrap_or(1) as i32),
                ),
                (
                    "boxProjection",
                    Value::I32(f.bool("m_BoxProjection").unwrap_or(false) as i32),
                ),
                (
                    "blendDistance",
                    Value::F32(f.float("m_BlendDistance").unwrap_or(1.) as f32),
                ),
                (
                    "hdr",
                    vector(
                        e,
                        vm,
                        Vec4::new(f.float("m_Intensity").unwrap_or(1.) as f32, 1., 0., 0.),
                    )?,
                ),
            ];
            probes.push(named(
                e,
                vm,
                "UnityEngine.Experimental.Rendering.VisibleReflectionProbe",
                &fields,
            )?);
        }
    }
    let mut objects = vec![];
    for (id, layer) in static_world::candidates(e).map_err(anyhow_err)? {
        if layers & 1u32.wrapping_shl(layer as u32) == 0 {
            continue;
        }
        let (center, extents) = renderer::world_bounds(e, vm, id)?;
        if flags & 32 == 0 && !test(planes, center, extents) {
            continue;
        }
        let (f, _) = props::component_fields(e, id)?;
        let queue = if let Some(mid) = renderer::shared_materials(e, vm, id)?
            .into_iter()
            .flatten()
            .next()
        {
            let q = material::material(e, vm, mid)?.render_queue;
            if q < 0 { 2000 } else { q }
        } else {
            2000
        };
        let selected = lights
            .iter()
            .enumerate()
            .filter(|(_, l)| l.affects(center, extents, layer))
            .map(|(i, _)| i)
            .collect();
        objects.push(Item {
            id,
            center,
            extents,
            layer,
            render_mask: f.int("m_RenderingLayerMask").unwrap_or(1) as i32,
            queue,
            casts: f.int("m_CastShadows") != Some(0),
            lights: selected,
        });
    }
    for (name, items) in [
        ("visibleLights", vl),
        ("visibleReflectionProbes", probes),
        ("visibleOffscreenVertexLights", vec![]),
    ] {
        let list = member(vm, out, name)?.as_object()?;
        vm.list_assign(list, items)?;
    }
    let map = (0..lights.len() as i32).collect();
    let ptr = e.gfx()?.srp.insert(Cull {
        camera,
        vp,
        origin,
        far,
        lights,
        objects,
        map,
    })?;
    let filter = named(
        e,
        vm,
        "UnityEngine.Experimental.Rendering.FilterResults",
        &[("m_CullResults", Value::NativeInt(ptr))],
    )?;
    put_fields(
        vm,
        out,
        &[
            ("cullResults", Value::NativeInt(ptr)),
            ("visibleRenderers", filter),
        ],
    )?;
    Ok(None)
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !e.unity_version.starts_with("2018.2.") {
        return;
    }
    on(
        vm,
        e,
        "UnityEngine.Experimental.Rendering.DrawRendererSettings",
        &["InitializeSortSettings"],
        2,
        true,
        |e, vm, a| parameters(e, vm, a, true),
    );
    on(
        vm,
        e,
        CULL,
        &["GetCullingParameters_Internal"],
        4,
        true,
        |e, vm, a| parameters(e, vm, a, false),
    );
    on(vm, e, CULL, &["INTERNAL_CALL_Internal_Cull"], 3, true, cull);
    on(
        vm,
        e,
        CULL,
        &["GetLightIndicesCount"],
        1,
        true,
        |e, _, a| {
            Ok(Some(Value::I32(
                e.gfx()?.srp.get(a[0].as_native_int()?)?.indices().len() as i32,
            )))
        },
    );
    on(vm, e, CULL, &["GetLightIndexMap"], 1, true, |e, vm, a| {
        let map = e.gfx()?.srp.get(a[0].as_native_int()?)?.map.clone();
        let ty = vm.builtin("System.Int32");
        Ok(Some(Value::Object(vm.new_array(
            ty,
            map.into_iter().map(Value::I32).collect(),
        )?)))
    });
    on(vm, e, CULL, &["SetLightIndexMap"], 2, true, |e, vm, a| {
        let data = vm
            .array_values(&a[1])?
            .iter()
            .map(Value::as_i32)
            .collect::<R<Vec<_>>>()?;
        e.gfx()?
            .srp
            .culls
            .get_mut(&a[0].as_native_int()?)
            .ok_or_else(|| host("expired CullResults"))?
            .remap(data)?;
        Ok(None)
    });
    on(vm, e, CULL, &["FillLightIndices"], 2, true, |e, vm, a| {
        let indices = e.gfx()?.srp.get(a[0].as_native_int()?)?.indices();
        compute::fill_indices(vm, &a[1], &indices)?;
        Ok(None)
    });
    shadows::install(vm, e);
    context::install(vm, e);
}
