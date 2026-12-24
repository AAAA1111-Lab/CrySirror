// SPDX-License-Identifier: MPL-2.0
//! Where the commands of a pipeline's command buffers draw.
//!
//! The renderer composes a camera's scene itself: its depth, shadow maps and
//! opaque copy come from the frame graph. Commands therefore name one of
//! three outputs: the camera's scene, a texture of the project, or a buffer
//! that only feeds the pipeline's own passes.
use super::*;
use crate::native::bind::{entity_ids, graphics};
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
    let camera = e.gfx()?.srp.camera;
    if let Some(cam) = camera
        && props::component_fields(e, cam)?.0.pptr("m_TargetTexture").is_some_and(|p| p.file_id == 0 && p.path_id == i64::from(id))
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
    if let Value::Object(_) = v {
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
        (_, Output::Texture(_)) => {
            e.warn("A command buffer copies the camera's image into a texture, which keeps its previous contents");
            Ok(())
        }
        // The composed scene already is the camera's output.
        _ => Ok(()),
    }
}

/// Apply a target, blit or draw command. `false`: not one of these.
pub(in crate::native::bind) fn execute(e: &Engine, vm: &mut Runtime, name: &str, a: &[Value]) -> R<bool> {
    match name {
        "GetTemporaryRT" if a.len() >= 6 => {
            let key = e.gfx()?.property_name(a[0].as_i32()?);
            // Negative sizes are fractions of the camera's pixels.
            let camera = e.gfx()?.gl.viewport;
            let size = |v: i32, full: f32| if v < 0 { (full as i64 / -i64::from(v)).max(1) } else { i64::from(v.max(1)) };
            let descriptor = vec![
                ("m_Width", size(a[1].as_i32()?, camera[2])), ("m_Height", size(a[2].as_i32()?, camera[3])),
                ("m_Depth", i64::from(a[3].as_i32()?)), ("m_Format", 0), ("m_AntiAliasing", 1), ("m_VolumeDepth", 1), ("m_Dimension", 2),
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
                Value::Object(_) => crate::native::bind::renamed6000::elements(vm, &a[0])?.into_iter().next(),
                v => Some(v.clone()),
            };
            let output = match first {
                Some(v) => output(e, vm, &v)?,
                None => Output::Internal,
            };
            select(e, output)?;
        }
        "ClearRenderTarget" => {
            // Flags: 1 color, 2 depth, 4 stencil; two booleans before 2021.2.
            let (color, at) = if matches!(a[1], Value::Struct(_)) { (a[0].as_i32()? & 1 != 0, 1) } else { (bool_arg(&a[1])?, 2) };
            let output = e.gfx()?.srp.output;
            if color && let Output::Texture(id) = output {
                let color = e.layouts.color(vm, &a[at])?;
                rendertexture::clear_color(e, id, color)?;
            }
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
                _ if covers_target(e)? => {}
                Output::Scene => {
                    let matrix = e.layouts.mat4(vm, &a[1])?;
                    graphics::queue_mesh(e, vm, &a[0], a[3].as_i32()?, matrix, &a[2])?;
                }
                Output::Texture(_) => e.warn("CommandBuffer.DrawMesh into a texture is not drawn"),
                Output::Internal | Output::Unset => {}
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
