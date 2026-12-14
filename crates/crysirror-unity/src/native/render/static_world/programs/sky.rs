// SPDX-License-Identifier: MPL-2.0
//! Camera background passes use the same DXBC linkage and asset ownership
//! as mesh draws. The camera translation cancels; only orientation matters.
use super::*;
use crate::native::{
    gfx::{MeshData, SubMesh},
    render::skybox::Submission,
};
use crysirror_core::{service::HostServices, state::ClientId};
use sp::cube::{Compression, Cube};

impl Programs {
    /// Preserve a face chain while a pass is being assembled over multiple
    /// frames, or while a cached mesh still draws it. Evict inactive bindings
    /// together with the generated asset so a later scene can upload again.
    pub(crate) fn release_unused_cubes(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        active: &std::collections::BTreeMap<u32, ProgramSpec>,
    ) -> Result<()> {
        use crysirror_core::path::{Mount, VfsPath};
        if self.cubes.is_empty() {
            return Ok(());
        }
        let unused: Vec<_> = self
            .cubes
            .iter()
            .filter_map(|(&id, path)| {
                (!self.cube_requests.contains(&id)
                    && !active
                        .values()
                        .any(|d| d.textures.iter().any(|t| t.image.as_ref() == Some(path))))
                .then_some(id)
            })
            .collect();
        for id in unused {
            let path = &self.cubes[&id];
            host.release_model(client, &VfsPath::new(Mount::Asset, path)?)?;
            self.draws
                .0
                .retain(|_, v| !v.textures.iter().any(|t| t.image.as_ref() == Some(path)));
            self.cubes.remove(&id);
        }
        Ok(())
    }

    pub(super) fn cube(
        &mut self,
        e: &Engine,
        host: &mut dyn HostServices,
        client: ClientId,
        id: i32,
    ) -> Result<Upload> {
        self.cube_requests.insert(id);
        if let Some(path) = self.cubes.get(&id) {
            return Ok(Upload::Ready(path.clone()));
        }
        let (cube, file, stream, inline) =
            props::with_fields(e, id, |fields, file| -> Result<_> {
                let edge = u32::try_from(fields.int("m_Width").context("cube width")?)?;
                ensure!(
                    fields.int("m_Height") == Some(edge.into())
                        && fields.int("m_ImageCount") == Some(6),
                    "expected six square texture faces"
                );
                let format = match fields.int("m_TextureFormat") {
                    Some(10) => Compression::Bc1,
                    Some(12) => Compression::Bc3,
                    Some(25) => Compression::Bc7,
                    other => bail!("unsupported cubemap format {other:?}"),
                };
                let cube = Cube {
                    edge,
                    format,
                    levels: u32::try_from(crate::unity6::mip_count(fields))?,
                };
                let len = cube.byte_len()?;
                let stream = fields
                    .fields("m_StreamData")
                    .filter(|s| s.int("size").unwrap_or(0) != 0);
                if let Some(s) = stream {
                    ensure!(
                        s.int("size") == Some(len as i64),
                        "cubemap face chain length"
                    );
                    let path = s.string("path").context("cubemap stream path")?.to_owned();
                    let offset = u64::try_from(s.int("offset").context("cubemap stream offset")?)?;
                    Ok((cube, file, Some((path, offset)), Vec::new()))
                } else {
                    let Some(crate::managed::Value::Bytes(b)) = fields.get("image data") else {
                        bail!("missing cubemap faces")
                    };
                    ensure!(b.len() == len, "cubemap inline length");
                    Ok((cube, file, None, b.clone()))
                }
            })??;
        let len = cube.byte_len()?;
        if !self.reserve(len as u64) {
            return Ok(Upload::Later);
        }
        let raw = if let Some((path, offset)) = stream {
            let files = e.files()?;
            let reader =
                material::texture_stream(&files, file, &path).context("missing cubemap stream")?;
            ensure!(
                offset.checked_add(len as u64).context("cubemap extent")? <= reader.len()?,
                "truncated cube"
            );
            let mut raw = Vec::new();
            raw.try_reserve_exact(len)?;
            raw.resize(len, 0);
            crate::read_exact(reader.as_ref(), offset, &mut raw)?;
            raw
        } else {
            inline
        };
        let glb = cube.encode(&raw)?;
        drop(raw);
        let path = match host.upload_model(client, 0x6400_0000 | (id as u32 & 0x00ff_ffff), &glb) {
            Ok(p) => p.relative().to_owned(),
            Err(crysirror_core::Error::Limit(_)) => return Ok(Upload::Later),
            Err(err) => return Err(err.into()),
        };
        self.cubes.insert(id, path.clone());
        Ok(Upload::Ready(path))
    }
}

fn sphere(geometry: &[[Vec3; 3]]) -> MeshData {
    let positions = geometry.iter().flatten().copied().collect::<Vec<_>>();
    let mut data = MeshData::default();
    data.uv[0] = positions.iter().map(|p| p.extend(1.)).collect();
    data.submeshes.push(SubMesh {
        topology: 0,
        base_vertex: 0,
        indices: (0..positions.len() as u32).collect(),
    });
    data.positions = positions;
    data
}

// Unity uses reversed depth. A zero clip z becomes the far plane after
// translation. Preserve the original w and perspective for interpolation.
fn background_projection(mut p: Mat4) -> Mat4 {
    p.x_axis.z = 0.;
    p.y_axis.z = 0.;
    p.z_axis.z = 0.;
    p.w_axis.z = 0.;
    p
}

pub(crate) fn draw_sky(
    programs: &mut Programs,
    e: &Engine,
    vm: &mut crysirror_dotnet::clr::Runtime,
    host: &mut dyn HostServices,
    client: ClientId,
    sky: &Submission,
    screen: [f32; 2],
) -> Result<Vec<ProgramSpec>> {
    static SPHERE: std::sync::OnceLock<MeshData> = std::sync::OnceLock::new();
    let data = SPHERE.get_or_init(|| sphere(sky.geometry));
    let m = material::material(e, vm, sky.material)?;
    let mut frame = Frame::new(e, sky.camera, screen)?;
    frame.projection = background_projection(frame.projection);
    let object = Mat4::from_translation(frame.camera);
    let mut passes = Vec::new();
    let shader = m.shader.context("sky without shader")?;
    let source = programs
        .shader(e, shader)
        .context("sky shader not available")?;
    let sub = source
        .0
        .sub_shaders
        .first()
        .context("missing sky subshader")?;
    // A six-sided sky uses per-face geometry, not six passes over a sphere.
    ensure!(
        source.0.name != "Skybox/6 Sided" && !source.0.texture_defaults.contains_key("_FrontTex"),
        "six-sided sky requires per-face geometry"
    );
    ensure!(
        !sub.passes.is_empty()
            && sub.passes.len() <= 32
            && sub
                .passes
                .iter()
                .all(|pass| pass.kind == 0 && !pass.extra_stages),
        "unsupported sky pass layout for {}",
        source.0.name
    );
    for pass in 0..sub.passes.len() {
        // Mesh ID zero is reserved for the built-in camera geometry. Each
        // pass has its own vertex signature, shader pair and pipeline state.
        let Some(r) = resolve(
            programs,
            e,
            host,
            client,
            &frame,
            &m,
            data,
            0,
            pass,
            false,
            false,
            Some(pass),
        )?
        else {
            break;
        };
        let uniforms = constants(e, &r.translated, &frame, object, &m)?;
        let mut state = r.state;
        state.depth_write = false;
        state.depth_compare = sp::Compare::LessEqual;
        passes.push(ProgramSpec {
            package: r.package,
            uniforms,
            textures: r.textures,
            samplers: r.samplers,
            state,
            queue: 1000 + pass as u16,
            skin: None,
        });
    }
    Ok(passes)
}

#[test]
fn sky_depth_preserves_perspective_and_never_occludes_geometry() {
    let p = d3d_projection(Mat4::perspective_rh_gl(1., 1.5, 0.3, 1000.));
    for v in [Vec3::NEG_Z, Vec3::new(0.3, 0.2, -0.8)] {
        let clip = p * v.extend(1.);
        let far = background_projection(p) * v.extend(1.);
        assert_eq!((far.x, far.y, far.w), (clip.x, clip.y, clip.w));
        assert_eq!(far.w - far.z, far.w);
        assert!(clip.z > far.z);
    }
}
