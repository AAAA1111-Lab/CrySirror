// SPDX-License-Identifier: MPL-2.0
//! Camera sky material and its built-in sphere input in Unity 2018.2.
mod geometry;
use crate::native::{
    Engine, R,
    bind::{auto, material, props, ui},
    loader,
    world::Kind,
};
use crysirror_dotnet::clr::Runtime;
use glam::Vec3;

pub(crate) struct Submission {
    pub camera: i32,
    pub material: i32,
    pub geometry: &'static [[Vec3; 3]],
    pub gamma: bool,
    /// (texture register, sampler register) for pass 0: (0,1), (1,0),
    /// (2,3), (3,2). The middle two are TextureCube. Pass 1 uses (0,0).
    pub sky_textures: [Option<i32>; 4],
    pub cirrus_texture: Option<i32>,
}

pub(crate) fn camera_material(e: &Engine, vm: &mut Runtime, camera: i32) -> R<Option<i32>> {
    let component = {
        let w = e.world()?;
        ui::component(&w, w.owner(camera)?, 45).filter(|&id| {
            w.obj(id)
                .is_ok_and(|o| matches!(&o.kind, Kind::Component(c) if c.enabled))
        })
    };
    if let Some(id) = component
        && let Some(mat) = props::object_id(e, vm, id, "m_CustomSkybox")?
    {
        return Ok(Some(mat));
    }
    let (fields, source) = auto::static_fields(e, "UnityEngine.RenderSettings")?;
    let Some(ptr) = fields.pptr("m_SkyboxMaterial").filter(|p| !p.is_null()) else {
        return Ok(None);
    };
    if ptr.file_id == props::INSTANCE_FILE {
        return Ok(i32::try_from(ptr.path_id)
            .ok()
            .filter(|id| e.world().is_ok_and(|w| w.objects.contains_key(id))));
    }
    let Some(file) = source else { return Ok(None) };
    let value = loader::load_pptr(e, vm, file, ptr)?;
    Ok(e.world()?.try_id(&value))
}

pub(crate) fn prepare(e: &Engine, vm: &mut Runtime, camera: i32) -> R<Option<Submission>> {
    let Some(id) = camera_material(e, vm, camera)? else {
        return Ok(None);
    };
    let mat = material::material(e, vm, id)?;
    // Program selection and validation belong to the renderer. The camera
    // selects its material independently of the shader name or bytecode hash.
    if mat.shader.is_none() {
        return Ok(None);
    }
    let gfx = e.gfx()?;
    let texture = |name: &str| {
        mat.textures
            .get(name)
            .and_then(|t| t.texture)
            .or_else(|| gfx.global_textures.get(name).copied())
    };
    Ok(Some(Submission {
        camera,
        material: id,
        geometry: geometry::triangles(),
        gamma: e.settings()?.quality.color_space == 0,
        sky_textures: ["_MoonTex", "_Stars", "_Galaxy", "_SatTex"].map(texture),
        cirrus_texture: texture("_CloudMap"),
    }))
}
