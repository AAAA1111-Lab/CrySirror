// SPDX-License-Identifier: MPL-2.0
//! Mono Camera surface metrics for authenticated Linux Player modules.
//! Keep the projection's automatic aspect and the managed viewport on the
//! same clipped rectangle. An explicit aspect or projection is independent.
use super::{C, CLASS_CAMERA, View, props, reset_override, screen_size, view_with_aspect};
use crate::{
    managed,
    native::{
        Engine, R, Shared,
        assets::Source,
        bind::{
            props::mono6::{
                asset_receiver, component_receiver, install_owned_handle_marshaller, matches_call,
                valid_reference, verified_linux_core,
            },
            rendertexture::CLASS_RENDER_TEXTURE,
        },
        host, world,
    },
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};
use glam::Vec2;

const RECT: &str = "UnityEngine.Rect";
const RT: &str = "UnityEngine.RenderTexture";
const NORMALIZED_RECT: &str = "m_NormalizedViewPortRect";
const TARGET: &str = "m_TargetTexture";
const ASPECT: &str = "crysirror.aspect";

/// Nominal surface extent for the ordinary single display or 2D target
/// texture. Resolve an already-loaded asset without a CLR reentry. An
/// unmaterialized serialized RenderTexture still carries its actual size.
pub(super) fn target_extent(e: &Engine, id: i32) -> R<Vec2> {
    let (ptr, file) = props::with_fields(e, id, |f, file| (f.pptr(TARGET), file))?;
    if let Some(ptr) = ptr.filter(|p| !p.is_null()) {
        fn dimensions(f: &managed::Fields) -> Option<Vec2> {
            let (w, h) = (f.int("m_Width")?, f.int("m_Height")?);
            (w > 0 && h > 0).then_some(Vec2::new(w as f32, h as f32))
        }
        let source = if ptr.file_id == props::INSTANCE_FILE {
            None
        } else if let Some(file) = file {
            e.files()?
                .resolve(file, ptr.file_id)
                .map_err(|err| host(err.to_string()))?
                .map(|file| Source {
                    file,
                    path_id: ptr.path_id,
                })
        } else {
            None
        };
        let live = if ptr.file_id == props::INSTANCE_FILE {
            i32::try_from(ptr.path_id).ok()
        } else if let Some(source) = source {
            e.loaded
                .lock()
                .map_err(|_| host("loaded Unity assets"))?
                .get(&source)
                .copied()
        } else {
            None
        };
        if let Some(id) = live {
            let live_rt = e
                .world()?
                .obj(id)
                .is_ok_and(|o| o.class == CLASS_RENDER_TEXTURE);
            if live_rt && let Some(size) = props::with_fields(e, id, |f, _| dimensions(f))? {
                return Ok(size);
            }
        } else if let Some(source) = source {
            let files = e.files()?;
            if files
                .files
                .get(source.file)
                .and_then(|f| f.file.object(source.path_id))
                .is_some_and(|object| object.class_id == CLASS_RENDER_TEXTURE)
                && let Some(size) =
                    dimensions(&files.decode(source).map_err(|err| host(err.to_string()))?)
            {
                return Ok(size);
            }
        }
    }
    Ok(screen_size(e))
}

fn clipped_rect(e: &Engine, id: i32, extent: Vec2) -> R<[f32; 4]> {
    let rect = props::get_floats(e, id, NORMALIZED_RECT, &[0.0, 0.0, 1.0, 1.0])?;
    let [x, y, w, h] = [
        rect[0] * extent.x,
        rect[1] * extent.y,
        rect[2] * extent.x,
        rect[3] * extent.y,
    ];
    let left = x.max(0.0).min(extent.x);
    let bottom = y.max(0.0).min(extent.y);
    Ok([
        left,
        bottom,
        ((x + w).min(extent.x) - left).max(0.0),
        ((y + h).min(extent.y) - bottom).max(0.0),
    ])
}

fn automatic_aspect(rect: [f32; 4]) -> f32 {
    if rect[3] == 0.0 {
        1.0
    } else {
        rect[2] / rect[3]
    }
}

pub(super) fn view_on_extent(e: &Engine, id: i32, extent: Vec2) -> R<View> {
    let pixel = clipped_rect(e, id, extent)?;
    view_with_aspect(e, id, pixel, automatic_aspect(pixel))
}

#[derive(Clone, Copy)]
enum Op {
    ReadAspect,
    WriteAspect,
    ResetAspect,
    ReadPixelRect,
    WritePixelRect,
    ReadPixelWidth,
    ReadPixelHeight,
    ReadTexture,
    WriteTexture,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, core)) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
    else {
        return;
    };
    if !verified_linux_core(e, core.module_version_id) {
        return;
    }
    let (Ok(camera), Ok(rect), Ok(rt)) = (
        vm.find_type(asm, C),
        vm.find_type(asm, RECT),
        vm.find_type(asm, RT),
    ) else {
        return;
    };
    let rect_ref = TypeSig::ByRef(Box::new(TypeSig::ValueType(rect.token)));
    let rt_return = if e.unity_version == "2023.1.22f1" {
        TypeSig::Class(rt.token)
    } else if install_owned_handle_marshaller(vm, e) {
        TypeSig::I
    } else {
        return;
    };
    let Some(calls) = [
        ("get_aspect_Injected", Op::ReadAspect, None, TypeSig::R4),
        (
            "set_aspect_Injected",
            Op::WriteAspect,
            Some(("System.Single", TypeSig::R4)),
            TypeSig::Void,
        ),
        ("ResetAspect_Injected", Op::ResetAspect, None, TypeSig::Void),
        (
            "get_pixelRect_Injected",
            Op::ReadPixelRect,
            Some(("UnityEngine.Rect&", rect_ref.clone())),
            TypeSig::Void,
        ),
        (
            "set_pixelRect_Injected",
            Op::WritePixelRect,
            Some(("UnityEngine.Rect&", rect_ref)),
            TypeSig::Void,
        ),
        (
            "get_pixelWidth_Injected",
            Op::ReadPixelWidth,
            None,
            TypeSig::I4,
        ),
        (
            "get_pixelHeight_Injected",
            Op::ReadPixelHeight,
            None,
            TypeSig::I4,
        ),
        (
            "get_targetTexture_Injected",
            Op::ReadTexture,
            None,
            rt_return.clone(),
        ),
        (
            "set_targetTexture_Injected",
            Op::WriteTexture,
            Some(("System.IntPtr", TypeSig::I)),
            TypeSig::Void,
        ),
    ]
    .into_iter()
    .map(|(name, op, param, ret)| {
        let mut types = vec![TypeSig::I];
        let mut names = vec!["System.IntPtr"];
        if let Some((name, t)) = param {
            names.push(name);
            types.push(t);
        }
        let found = vm.find_method(asm, C, name, types.len()).ok()?;
        let decl = vm.assembly(asm).ok()?.method(found.token).ok()?;
        (matches_call(decl, &types, &ret) && !vm.has_any_binding(C, name, types.len(), true))
            .then_some((MethodKey::new(C, name, &names, true), op, names.len()))
    })
    .collect::<Option<Vec<_>>>() else {
        return;
    };
    match e.gfx() {
        Ok(mut gfx) => gfx.cameras.exact_surface_geometry = true,
        Err(_) => return,
    }

    for (key, op, arity) in calls {
        let (e, camera, rect, rt) = (e.clone(), camera.clone(), rect.clone(), rt.clone());
        let handle_return = rt_return == TypeSig::I;
        vm.bind(key, move |vm, a| {
            if a.len() != arity {
                return Err(host("unexpected Camera surface ABI"));
            }
            let obj = component_receiver(&e, vm, &camera, CLASS_CAMERA, &a[0])?;
            let id = e.world()?.id(&obj)?;
            match op {
                Op::ReadAspect => {
                    let pixel = clipped_rect(&e, id, target_extent(&e, id)?)?;
                    Ok(Some(Value::F32(props::get_num(
                        &e,
                        id,
                        ASPECT,
                        f64::from(automatic_aspect(pixel)),
                    )? as f32)))
                }
                Op::WriteAspect => {
                    let Value::F32(value) = a[1] else {
                        return Err(host("Camera aspect requires Single"));
                    };
                    props::update_fields(&e, id, |f| {
                        props::set_field(f, ASPECT, managed::Value::Float(f64::from(value)))
                    })?;
                    Ok(None)
                }
                Op::ResetAspect => {
                    props::update_fields(&e, id, |f| reset_override(f, ASPECT))?;
                    Ok(None)
                }
                Op::ReadPixelRect | Op::WritePixelRect => {
                    if !valid_reference(vm, &a[1], Some(&rect))? {
                        return Err(host("Camera pixelRect requires an exact Rect byref"));
                    }
                    let extent = target_extent(&e, id)?;
                    if matches!(op, Op::ReadPixelRect) {
                        e.layouts
                            .put_rect(vm, &a[1], clipped_rect(&e, id, extent)?)?;
                    } else {
                        let [x, y, w, h] = e.layouts.rect(vm, &a[1])?;
                        let v = if extent.x > 0.0 && extent.y > 0.0 {
                            vec![x / extent.x, y / extent.y, w / extent.x, h / extent.y]
                        } else {
                            vec![0.0; 4]
                        };
                        props::update_fields(&e, id, |f| {
                            props::set_field(f, NORMALIZED_RECT, managed::Value::Floats(v))
                        })?;
                    }
                    Ok(None)
                }
                Op::ReadPixelWidth | Op::ReadPixelHeight => {
                    let pixel = clipped_rect(&e, id, target_extent(&e, id)?)?;
                    let i = usize::from(matches!(op, Op::ReadPixelHeight));
                    // Pixel endpoints are rounded independently on the native
                    // standalone path, not the fractional width/height alone.
                    let (start, len) = (pixel[i], pixel[i + 2]);
                    Ok(Some(Value::I32(
                        ((start + len).round() - start.round()) as i32,
                    )))
                }
                Op::ReadTexture => {
                    let value = props::get_object(&e, vm, id, TARGET)?;
                    if value.is_null() {
                        return Ok(Some(if handle_return {
                            Value::NativeInt(0)
                        } else {
                            Value::Null
                        }));
                    }
                    let target = e.world()?.try_id(&value).ok_or_else(world::destroyed)?;
                    if asset_receiver(
                        &e,
                        vm,
                        &rt,
                        CLASS_RENDER_TEXTURE,
                        &Value::NativeInt(target as isize),
                    )? != value
                    {
                        return Err(world::destroyed());
                    }
                    Ok(Some(if handle_return {
                        Value::NativeInt(e.world()?.marshal_handle(vm, target)?)
                    } else {
                        value
                    }))
                }
                Op::WriteTexture => {
                    let value = if a[1] == Value::NativeInt(0) {
                        Value::Null
                    } else {
                        asset_receiver(&e, vm, &rt, CLASS_RENDER_TEXTURE, &a[1])?
                    };
                    props::set_object(&e, id, TARGET, &value)?;
                    Ok(None)
                }
            }
        });
    }
}

#[cfg(test)]
#[path = "modern_surface_tests.rs"]
mod tests;
