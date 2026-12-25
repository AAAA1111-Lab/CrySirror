// SPDX-License-Identifier: MPL-2.0
//! Where the commands of a pipeline's command buffers draw.
//!
//! The renderer composes a camera's scene itself: its depth, shadow maps and
//! opaque copy come from the frame graph. Commands therefore name one of
//! three outputs: the camera's scene, a texture of the project, or a buffer
//! that only feeds the pipeline's own passes.
use super::*;
use crate::native::bind::{entity_ids, format_utility, graphics};
use crate::native::gfx::MaterialData;
use crate::native::math::bool_arg;
use glam::Vec2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Output {
    /// No command buffer chose a target: the bound render texture, else the
    /// camera.
    #[default]
    Unset,
    Scene,
    Texture(i32),
    Internal,
}

/// `CommandBuffer.BeginRenderPass`: where each subpass draws.
pub(crate) struct NativePass {
    outputs: Vec<Output>,
    subpass: usize,
}

/// A `GetTemporaryRT` name and, once something draws into it, its texture.
pub(crate) struct Temporary {
    descriptor: Vec<(&'static str, i64)>,
    texture: Option<i32>,
}

/// Camera colour buffers of the Universal pipeline.
const SCENE: &[&str] = &["_CameraColor", "_CameraTargetAttachment"];
/// Its buffers which no project pass reads as a finished image.
const INTERNAL: &[&str] = &[
    "_AdditionalLight", "_AfterPostProcess", "_BlendTexture", "_Bloom", "_CameraDepth", "_CameraNormals", "_CameraOpaque",
    "_CameraRenderingLayers", "_DebugScreen", "_DepthInfo", "_DofTexture", "_EdgeColor", "_EdgeStencil", "_EdgeTexture", "_Empty",
    "_FullCoC", "_GBuffer", "_HalfCoC", "_InternalGradingLut", "_InternalLut", "_MainLightShadow", "_MotionVector", "_OverlayUI",
    "_PingTexture", "_PongTexture", "_SSAO", "_ScalingSetup", "_ScreenSpace", "_StreakTex", "_TempTarget", "_TileDepthInfo", "_UpscaledTexture",
];

fn classify(name: &str) -> Option<Output> {
    let starts = |list: &[&str]| list.iter().any(|p| name.starts_with(p));
    if starts(SCENE) && !name.contains("Depth") {
        Some(Output::Scene)
    } else if starts(INTERNAL) || starts(SCENE) {
        Some(Output::Internal)
    } else {
        None
    }
}

fn of_texture(e: &Engine, id: i32) -> R<Output> {
    let (name, class) = {
        let w = e.world()?;
        let o = w.obj(id)?;
        (o.name.clone(), o.class)
    };
    if let Some(output) = classify(&name) {
        return Ok(output);
    }
    let camera = {
        let g = e.gfx()?;
        g.srp.camera.or(g.srp.alone)
    };
    // A script's reference holds the instance id.
    if let Some(cam) = camera
        && props::component_fields(e, cam)?.0.pptr("m_TargetTexture").is_some_and(|p| matches!(p.file_id, 0 | props::INSTANCE_FILE) && p.path_id == i64::from(id))
    {
        return Ok(Output::Scene);
    }
    if rendertexture::is_render_texture(class) {
        // Formats 1 and 3 store depth.
        let format = props::component_fields(e, id)?.0.int("m_Format").unwrap_or(0);
        if matches!(format, 1 | 3) {
            return Ok(Output::Internal);
        }
    }
    Ok(Output::Texture(id))
}

/// The output a `RenderTargetIdentifier` names.
fn output(e: &Engine, vm: &mut Runtime, v: &Value) -> R<Output> {
    if matches!(v, Value::Object(_) | Value::Null) {
        let id = e.world()?.try_id(v);
        return id.map_or(Ok(Output::Internal), |id| of_texture(e, id));
    }
    // BuiltinRenderTextureType.
    match member(vm, v, "m_Type")?.as_i32()? {
        -4 => {
            let name = e.gfx()?.property_name(member(vm, v, "m_NameID")?.as_i32()?);
            if let Some(output) = classify(&name) {
                return Ok(output);
            }
            if let Some(id) = temporary(e, vm, &name)? {
                return Ok(Output::Texture(id));
            }
            let global = e.gfx()?.global_textures.get(&name).copied();
            global.map_or(Ok(Output::Internal), |id| of_texture(e, id))
        }
        -2 | -1 => match entity_ids::field(vm, v, &["m_InstanceID", "m_EntityId"])? {
            0 => Ok(Output::Internal),
            id => of_texture(e, id),
        },
        1 => Ok(e.gfx()?.srp.output),
        2 => Ok(Output::Scene),
        _ => Ok(Output::Internal),
    }
}

/// The texture behind a live `GetTemporaryRT` name, created on first use.
fn temporary(e: &Engine, vm: &mut Runtime, name: &str) -> R<Option<i32>> {
    let descriptor = match e.gfx()?.srp.temporaries.get(name) {
        None => return Ok(None),
        Some(Temporary { texture: Some(id), .. }) => return Ok(Some(*id)),
        Some(t) => t.descriptor.clone(),
    };
    let texture = rendertexture::temporary(e, vm, descriptor)?.ok_or_else(|| host("temporary render texture"))?;
    let id = e.world()?.id(&texture)?;
    let mut g = e.gfx()?;
    if let Some(t) = g.srp.temporaries.get_mut(name) {
        t.texture = Some(id);
    }
    g.global_textures.insert(name.to_owned(), id);
    Ok(Some(id))
}

fn release(e: &Engine, name: &str) -> R<()> {
    let frame = e.clock()?.frame;
    let mut g = e.gfx()?;
    if let Some(Temporary { texture: Some(id), .. }) = g.srp.temporaries.remove(name)
        && let Some(t) = g.temporary_textures.get_mut(&id)
    {
        t.release(frame);
    }
    Ok(())
}

pub(super) fn select(e: &Engine, output: Output) -> R<()> {
    if let Output::Texture(id) = output {
        rendertexture::ensure_pixels(e, id)?;
    }
    e.gfx()?.srp.output = output;
    Ok(())
}

/// Whether the view and projection last set map a quad straight to the target.
fn covers_target(e: &Engine) -> R<bool> {
    let g = e.gfx()?;
    Ok(g.gl.projection * g.gl.model_view == Mat4::IDENTITY)
}

fn copy(e: &Engine, source: Output, target: Output, material: Option<i32>, scale: Vec2, offset: Vec2) -> R<()> {
    match (source, target) {
        (Output::Texture(from), Output::Texture(to)) => {
            graphics::note_shader(e, material);
            graphics::blit(e, Some(from), Some(to), scale, offset)
        }
        (_, Output::Texture(to)) => {
            let name = e.world()?.obj(to)?.name.clone();
            e.warn(format!("A command buffer copies the camera's image into texture {name:?}, which keeps its previous contents"));
            Ok(())
        }
        // The composed scene already is the camera's output.
        _ => Ok(()),
    }
}

/// A full-screen draw, as the pipeline packages copy an image: the source is
/// `_BlitTexture` of the draw or of the frame.
fn blit_draw(e: &Engine, a: &[Value], block: Option<&MaterialData>, target: Output) -> R<()> {
    const SOURCE: &str = "_BlitTexture";
    const SCALE: &str = "_BlitScaleBias";
    let Output::Texture(_) = target else { return Ok(()) };
    let (source, scale) = {
        let g = e.gfx()?;
        let own = block.and_then(|b| b.textures.get(SOURCE)?.texture);
        let scale = block.and_then(|b| b.colors.get(SCALE)).or_else(|| g.global_vectors.get(SCALE));
        (own.or_else(|| g.global_textures.get(SOURCE).copied()), scale.copied())
    };
    let Some(source) = source else {
        e.warn("A command buffer draws a full-screen pass into a texture without a source image; it is not drawn");
        return Ok(());
    };
    let material = a[1..3].iter().find_map(|v| e.world().ok()?.try_id(v));
    let scale = scale.filter(|s| s.x != 0. || s.y != 0.).unwrap_or(Vec4::new(1., 1., 0., 0.));
    copy(e, of_texture(e, source)?, target, material, scale.truncate().truncate(), Vec2::new(scale.z, scale.w))
}

/// Apply a target, blit or draw command. `false`: not one of these.
pub(in crate::native::bind) fn execute(e: &Engine, vm: &mut Runtime, name: &str, a: &[Value], rows: &[Vec<Value>], block: Option<&MaterialData>) -> R<bool> {
    match name {
        "GetTemporaryRT" if a.len() >= 6 => {
            let key = e.gfx()?.property_name(a[0].as_i32()?);
            // Negative sizes are fractions of the camera's pixels.
            let camera = e.gfx()?.gl.viewport;
            let size = |v: i32, full: f32| if v < 0 { (full as i64 / -i64::from(v)).max(1) } else { i64::from(v.max(1)) };
            // From 2023.2 two formats replace the depth bits.
            let depth = if a.len() >= 11 { format_utility::depth_stencil_bits(a[5].as_i32()?).0 } else { a[3].as_i32()? };
            let descriptor = vec![
                ("m_Width", size(a[1].as_i32()?, camera[2])), ("m_Height", size(a[2].as_i32()?, camera[3])),
                ("m_Depth", depth.into()), ("m_Format", 0), ("m_AntiAliasing", 1), ("m_VolumeDepth", 1), ("m_Dimension", 2),
            ];
            release(e, &key)?;
            e.gfx()?.srp.temporaries.insert(key, Temporary { descriptor, texture: None });
        }
        "GetTemporaryRTWithDescriptor" => {
            let key = e.gfx()?.property_name(a[0].as_i32()?);
            let descriptor = rendertexture::read_descriptor(e, vm, &a[1])?;
            release(e, &key)?;
            e.gfx()?.srp.temporaries.insert(key, Temporary { descriptor, texture: None });
        }
        "ReleaseTemporaryRT" => {
            let key = e.gfx()?.property_name(a[0].as_i32()?);
            release(e, &key)?;
        }
        _ if name.starts_with("SetRenderTarget") => {
            let first = match &a[0] {
                _ if !rows.is_empty() => rows[0].first().cloned(),
                v => Some(v.clone()),
            };
            let output = match first {
                Some(v) => output(e, vm, &v)?,
                None => Output::Internal,
            };
            select(e, output)?;
        }
        "ClearRenderTarget" | "ClearRenderTargetSingle_Internal" => {
            // Flags: 1 color, 2 depth, 4 stencil; two booleans before 2021.2.
            let (color, at) = if matches!(a[1], Value::Struct(_)) { (a[0].as_i32()? & 1 != 0, 1) } else { (bool_arg(&a[1])?, 2) };
            let output = e.gfx()?.srp.output;
            if color && let Output::Texture(id) = output {
                let color = e.layouts.color(vm, &a[at])?;
                rendertexture::clear_color(e, id, color)?;
            }
        }
        "BeginRenderPass_Internal" => {
            let [attachments, passes, ..] = rows else { return Err(host("render pass without attachments")) };
            let mut targets = Vec::new();
            for attachment in attachments {
                let target = member(vm, attachment, "m_LoadStoreTarget")?;
                let target = output(e, vm, &target)?;
                // RenderBufferLoadAction.Clear.
                if member(vm, attachment, "m_LoadAction")?.as_i32()? == 1 && let Output::Texture(id) = target {
                    let color = member(vm, attachment, "m_ClearColor")?;
                    let color = e.layouts.color(vm, &color)?;
                    rendertexture::clear_color(e, id, color)?;
                }
                targets.push(target);
            }
            let mut outputs = Vec::new();
            for pass in passes {
                let colors = member(vm, pass, "colorOutputs")?;
                outputs.push(match member(vm, &colors, "activeAttachments")?.as_i32()? {
                    0 => Output::Internal,
                    _ => {
                        let first = member(vm, &colors, "a0")?.as_i32()?;
                        *usize::try_from(first).ok().and_then(|i| targets.get(i)).ok_or_else(|| host("render pass attachment index"))?
                    }
                });
            }
            select(e, outputs.first().copied().unwrap_or(Output::Internal))?;
            e.gfx()?.srp.native_pass = Some(NativePass { outputs, subpass: 0 });
        }
        "NextSubPass_Internal" => {
            let next = {
                let mut g = e.gfx()?;
                let pass = g.srp.native_pass.as_mut().ok_or_else(|| host("NextSubPass outside a render pass"))?;
                pass.subpass += 1;
                pass.outputs.get(pass.subpass).copied()
            };
            select(e, next.ok_or_else(|| host("render pass has no further subpass"))?)?;
        }
        "EndRenderPass_Internal" => {
            e.gfx()?.srp.native_pass.take().ok_or_else(|| host("EndRenderPass outside a render pass"))?;
        }
        "ClearRenderTargetMulti_Internal" => {
            let first = crate::native::bind::renamed6000::elements(vm, &a[1])?.into_iter().next();
            let output = e.gfx()?.srp.output;
            if a[0].as_i32()? & 1 != 0 && let (Output::Texture(id), Some(color)) = (output, first) {
                let color = e.layouts.color(vm, &color)?;
                rendertexture::clear_color(e, id, color)?;
            }
        }
        "SetupCameraProperties_Internal" => {
            let camera = e.world()?.id(&a[0])?;
            let view = crate::native::bind::camera::view(e, camera)?;
            let mut g = e.gfx()?;
            g.gl.model_view = view.world_to_camera;
            g.gl.projection = view.projection;
        }
        "SetViewMatrix" | "SetProjectionMatrix" => {
            let m = e.layouts.mat4(vm, &a[0])?;
            let mut g = e.gfx()?;
            *(if name == "SetViewMatrix" { &mut g.gl.model_view } else { &mut g.gl.projection }) = m;
        }
        "Internal_GenerateMips" => {
            if let Output::Texture(id) = output(e, vm, &a[0])? {
                rendertexture::generate_mips(e, id)?;
            }
        }
        // (source, element, mip, x, y, width, height, target, element, mip,
        // x, y, mode); the mode tells how many of them count.
        "CopyTexture_Internal" => {
            let (from, to) = (output(e, vm, &a[0])?, output(e, vm, &a[7])?);
            let (Output::Texture(from), Output::Texture(to)) = (from, to) else {
                copy(e, from, to, None, Vec2::ONE, Vec2::ZERO)?;
                return Ok(true);
            };
            let from = e.world()?.wrapper(from)?;
            let to = e.world()?.wrapper(to)?;
            let mut args = vec![from];
            match a[12].as_i32()? {
                1 => args.push(to),
                2 => args.extend([a[1].clone(), to, a[8].clone()]),
                3 => args.extend([a[1].clone(), a[2].clone(), to, a[8].clone(), a[9].clone()]),
                _ => args.extend(a[1..7].iter().cloned().chain([to]).chain(a[8..12].iter().cloned())),
            }
            graphics::copy_texture(e, &args)?;
        }
        "SetViewProjectionMatrices" => {
            let (view, projection) = (e.layouts.mat4(vm, &a[0])?, e.layouts.mat4(vm, &a[1])?);
            let mut g = e.gfx()?;
            g.gl.model_view = view;
            g.gl.projection = projection;
        }
        "Blit_Texture" | "Blit_Identifier" => {
            let (from, to) = (output(e, vm, &a[0])?, output(e, vm, &a[1])?);
            let material = e.world()?.try_id(&a[2]);
            let (scale, offset) = (e.layouts.vec2(vm, &a[4])?, e.layouts.vec2(vm, &a[5])?);
            // Blit leaves its destination bound.
            select(e, to)?;
            copy(e, from, to, material, scale, offset)?;
        }
        "Internal_DrawMesh" => {
            let output = e.gfx()?.srp.output;
            match output {
                _ if covers_target(e)? => blit_draw(e, a, block, output)?,
                Output::Scene => {
                    let matrix = e.layouts.mat4(vm, &a[1])?;
                    graphics::queue_mesh(e, vm, &a[0], a[3].as_i32()?, matrix, &a[2])?;
                }
                Output::Texture(_) => e.warn("CommandBuffer.DrawMesh into a texture is not drawn"),
                Output::Internal | Output::Unset => {}
            }
        }
        "Internal_DrawRenderer" => {
            let renderer = e.world()?.id(&a[0])?;
            let output = e.gfx()?.srp.output;
            let mesh = crate::native::bind::renderer::renderer_mesh(e, vm, renderer)?;
            let class = e.world()?.obj(renderer)?.class;
            match (output, mesh) {
                (Output::Scene, Some(mesh)) if class == 23 => {
                    let matrix = {
                        let w = e.world()?;
                        let owner = w.owner(renderer)?;
                        w.world_matrix(w.transform_of(owner)?)?
                    };
                    let mesh = e.world()?.wrapper(mesh)?;
                    graphics::queue_mesh(e, vm, &mesh, a[2].as_i32()?, matrix, &a[1])?;
                }
                (Output::Internal | Output::Unset, _) | (_, None) => {}
                _ => e.warn("CommandBuffer.DrawRenderer of a skinned mesh or into a texture is not drawn"),
            }
        }
        // (mesh, submesh, material, pass, matrices, count, properties)
        "Internal_DrawMeshInstanced" => {
            let output = e.gfx()?.srp.output;
            match output {
                Output::Scene => {
                    let matrices = vm.array_values(&a[4])?;
                    for matrix in matrices.iter().take(a[5].as_i32()?.max(0) as usize) {
                        let matrix = e.layouts.mat4(vm, matrix)?;
                        graphics::queue_mesh(e, vm, &a[0], a[1].as_i32()?, matrix, &a[2])?;
                    }
                }
                Output::Texture(_) => e.warn("CommandBuffer.DrawMeshInstanced into a texture is not drawn"),
                Output::Internal | Output::Unset => {}
            }
        }
        // (matrix, material, pass, topology, vertices, instances, properties)
        "Internal_DrawProcedural" => {
            let output = e.gfx()?.srp.output;
            if matches!(a[4].as_i32()?, 3 | 4) && a[5].as_i32()? <= 1 {
                blit_draw(e, a, block, output)?;
            } else if matches!(output, Output::Scene | Output::Texture(_)) {
                e.warn("CommandBuffer.DrawProcedural of more than a full-screen triangle is not drawn");
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The texture a `SetGlobalTexture` command publishes, if the project owns it.
pub(in crate::native::bind) fn global_texture(e: &Engine, vm: &mut Runtime, v: &Value) -> R<Option<i32>> {
    Ok(match output(e, vm, v)? {
        Output::Texture(id) => Some(id),
        _ => None,
    })
}

/// Light modes whose result the renderer produces itself.
pub(super) fn auxiliary(mode: &str) -> bool {
    ["DepthOnly", "DepthNormals", "DepthNormalsOnly", "ShadowCaster", "Meta", "MotionVectors", "XRMotionVectors"].contains(&mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pipeline_buffers_are_told_from_project_textures() {
        for name in ["_CameraColorTexture", "_CameraColorAttachmentA_1920x1080_B10G11R11_UFloatPack32_Tex2D"] {
            assert_eq!(classify(name), Some(Output::Scene), "{name}");
        }
        for name in ["_CameraDepthAttachment", "_CameraColorDepth", "_MainLightShadowmapTexture", "_InternalGradingLut"] {
            assert_eq!(classify(name), Some(Output::Internal), "{name}");
        }
        assert_eq!(classify("_OutlineMask"), None);
    }
}
