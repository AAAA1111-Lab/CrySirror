// SPDX-License-Identifier: MPL-2.0
//! Camera-relative LODGroup selection before material/mesh preparation.
use super::{ASSET_SCENE, Engine, Kind, Mat4, Result, Vec3, camera, props};
use crate::{
    managed::{Fields, Value},
    native::assets::Source,
};
use std::collections::HashSet;

struct Projection {
    eye: Vec3,
    magnitude: f32,
    perspective: bool,
    minimum: usize,
}

impl Projection {
    fn new(view: &camera::View, quality: &Fields) -> Self {
        let bias = quality.float("lodBias").unwrap_or(1.) as f32;
        Self {
            eye: view.world_to_camera.inverse().w_axis.truncate(),
            magnitude: 0.5 * view.projection.y_axis.y.abs() * bias.max(0.),
            perspective: view.projection.w_axis.w == 0.,
            minimum: quality.int("maximumLODLevel").unwrap_or(0).max(0) as usize,
        }
    }

    fn height(&self, group: &Fields, matrix: Mat4) -> Option<f32> {
        let center = group
            .components("m_LocalReferencePoint")
            .filter(|v| v.len() >= 3)
            .map_or(Vec3::ZERO, |v| Vec3::from_slice(&v));
        let scale = [matrix.x_axis, matrix.y_axis, matrix.z_axis]
            .into_iter()
            .map(|v| v.truncate().length())
            .fold(0., f32::max);
        let distance = if self.perspective {
            matrix.transform_point3(center).distance(self.eye).max(1e-6)
        } else {
            1.
        };
        let height = self.magnitude * group.float("m_Size")? as f32 * scale / distance;
        height.is_finite().then_some(height)
    }

    fn select(&self, group: &Fields, matrix: Mat4, levels: &[Value]) -> Option<usize> {
        let forced = group.int("crysirror:forcedLOD").unwrap_or(-1);
        if forced >= 0 {
            return Some((forced as usize).min(levels.len() - 1));
        }
        let height = self.height(group, matrix)?;
        let minimum = self.minimum.min(levels.len() - 1);
        for (i, level) in levels.iter().enumerate().skip(minimum) {
            let Value::Struct(level) = level else {
                return None;
            };
            if height >= level.float("screenRelativeHeight")? as f32 {
                return Some(i);
            }
        }
        Some(levels.len()) // below the last threshold
    }
}

// Renderer references can be shared by multiple levels. Keep the union of
// selected renderers, even when a later level lists the same ID.
fn classify(
    group: &Fields,
    matrix: Mat4,
    projection: &Projection,
    mut resolve: impl FnMut(crate::PPtr) -> Option<(i32, i32)>,
    members: &mut HashSet<i32>,
    selected: &mut HashSet<i32>,
) {
    let Some(levels) = group.array("m_LODs").filter(|l| !l.is_empty()) else {
        return;
    };
    let Some(want) = projection.select(group, matrix, levels) else {
        return;
    };
    let mut last_mesh = Vec::new();
    let mut current = Vec::new();
    for (i, level) in levels.iter().enumerate() {
        let Value::Struct(l) = level else { continue };
        current.clear();
        let mut billboard = false;
        for entry in l.array("renderers").unwrap_or_default() {
            let Value::Struct(r) = entry else { continue };
            let Some((id, class)) = r
                .pptr("renderer")
                .filter(|p| !p.is_null())
                .and_then(&mut resolve)
            else {
                continue;
            };
            match class {
                23 | 137 => {
                    members.insert(id);
                    current.push(id);
                }
                227 => billboard = true,
                _ => {}
            }
        }
        if i == want {
            // Billboards aren't submitted by the mesh path. Retain one
            // coarser mesh for that interval only, never for empty levels.
            let chosen = if billboard && current.is_empty() {
                &last_mesh
            } else {
                &current
            };
            selected.extend(chosen.iter().copied());
        }
        if !current.is_empty() {
            std::mem::swap(&mut last_mesh, &mut current);
        }
    }
}

pub(super) fn filter(
    e: &Engine,
    view: &camera::View,
    renderers: &mut Vec<(i32, i32)>,
) -> Result<()> {
    let quality =
        super::super::super::bind::auto::static_fields(e, "UnityEngine.QualitySettings")?.0;
    let projection = Projection::new(view, &quality);
    let w = e.world()?;
    let groups = w.component_ids(205);
    if groups.is_empty() {
        return Ok(());
    }
    let loaded = e
        .loaded
        .lock()
        .map_err(|_| anyhow::anyhow!("loaded object lock poisoned"))?;
    let mut members = HashSet::new();
    let mut selected = HashSet::new();
    for &id in groups {
        let Kind::Component(c) = &w.obj(id)?.kind else {
            continue;
        };
        if !c.enabled || !w.active_in_hierarchy(c.go) || w.go(c.go)?.scene == ASSET_SCENE {
            continue;
        }
        let matrix = w.world_matrix(w.transform_of(c.go)?)?;
        classify(
            &c.fields,
            matrix,
            &projection,
            |ptr| {
                // Only references to scene objects or instantiated components
                // participate. Do not instantiate assets to decide visibility.
                let id = match ptr.file_id {
                    props::INSTANCE_FILE => i32::try_from(ptr.path_id).ok()?,
                    0 => *loaded.get(&Source {
                        file: c.file?,
                        path_id: ptr.path_id,
                    })?,
                    _ => return None,
                };
                Some((id, w.objects.get(&id)?.class))
            },
            &mut members,
            &mut selected,
        );
    }
    renderers.retain(|(id, _)| !members.contains(id) || selected.contains(id));
    Ok(())
}

// Static batching puts several renderers into one world-space mesh.
// Its whole-mesh AABB cannot distinguish their visibility. Keep only the
// bounds of each referenced index range, never a second copy of the mesh.
#[derive(Default)]
pub(super) struct BatchBounds {
    ranges: std::collections::HashMap<(i32, usize, usize), BatchRange>,
}

struct BatchRange {
    mesh: std::sync::Weak<crate::native::gfx::MeshData>,
    revision: u64,
    bounds: Option<(Vec3, Vec3)>,
}

impl BatchBounds {
    pub(super) fn retire(&mut self) {
        self.ranges.retain(|_, range| range.mesh.strong_count() != 0);
    }

    pub(super) fn get(
        &mut self,
        id: i32,
        mesh: &std::sync::Arc<crate::native::gfx::MeshData>,
        (start, count): (usize, usize),
    ) -> Option<(Vec3, Vec3)> {
        let key = (id, start, count);
        if let Some(hit) = self.ranges.get(&key)
            && hit.revision == mesh.revision
            && hit.mesh.as_ptr() == std::sync::Arc::as_ptr(mesh)
        {
            return hit.bounds;
        }
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for sub in mesh.submeshes.get(start..start.checked_add(count)?)? {
            if sub.topology != 0 || !sub.indices.len().is_multiple_of(3) {
                return None;
            }
            for &index in &sub.indices {
                let v = *mesh.positions.get(index.checked_add(sub.base_vertex)? as usize)?;
                if !v.is_finite() {
                    return None;
                }
                min = min.min(v);
                max = max.max(v);
            }
        }
        let center = min * 0.5 + max * 0.5;
        let bounds = center.is_finite().then_some((center, max - center));
        self.ranges.insert(key, BatchRange {
            mesh: std::sync::Arc::downgrade(mesh), revision: mesh.revision, bounds,
        });
        bounds
    }
}

// A plane may exclude an entire local AABB only when the support point
// is outside it. Skinned, cloth and shader-displaced bounds need a margin.
pub(crate) fn outside(clip: Mat4, (center, extent): (Vec3, Vec3)) -> bool {
    if !extent.is_finite() || extent.max_element() <= 0. || extent.min_element() < 0. {
        return false;
    }
    let c = clip * center.extend(1.);
    let e = extent + Vec3::splat(extent.max_element() * 0.15);
    for axis in 0..3 {
        for sign in [-1., 1.] {
            let n = Vec3::new(
                clip.x_axis.w + sign * clip.x_axis[axis],
                clip.y_axis.w + sign * clip.y_axis[axis],
                clip.z_axis.w + sign * clip.z_axis[axis],
            );
            if c.w + sign * c[axis] + n.abs().dot(e) < 0. {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;
    #[test]
    fn static_batch_visibility_uses_only_its_range_and_releases_old_mesh() {
        use crate::native::gfx::{MeshData, SubMesh};
        let sub = |base_vertex| SubMesh { base_vertex, indices: vec![0, 1, 2], ..Default::default() };
        let mut mesh = std::sync::Arc::new(MeshData {
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::X * 8.,
                Vec3::X * 9., Vec3::X * 8. + Vec3::Y],
            submeshes: vec![sub(0), sub(3), sub(u32::MAX)],
            ..Default::default()
        });
        let mut cache = BatchBounds::default();
        assert!(!outside(Mat4::IDENTITY, cache.get(1, &mesh, (0, 1)).unwrap()));
        assert!(outside(Mat4::IDENTITY, cache.get(1, &mesh, (1, 1)).unwrap()));
        assert!(!outside(Mat4::IDENTITY, cache.get(1, &mesh, (0, 2)).unwrap()));
        assert!(cache.get(1, &mesh, (2, 1)).is_none());
        assert!(cache.get(1, &mesh, (0, 4)).is_none());
        std::sync::Arc::make_mut(&mut mesh).submeshes[1] = sub(0);
        assert!(!outside(Mat4::IDENTITY, cache.get(1, &mesh, (1, 1)).unwrap()));
        drop(mesh);
        cache.retire();
        assert!(cache.ranges.is_empty());
    }

    fn view(orthographic: bool) -> camera::View {
        camera::View {
            world_to_camera: Mat4::IDENTITY,
            pixel: [0., 0., 1920., 1080.],
            projection: if orthographic {
                Mat4::orthographic_rh_gl(-10., 10., -10., 10., 0.1, 100.)
            } else {
                Mat4::perspective_rh_gl(std::f32::consts::FRAC_PI_2, 1., 0.1, 100.)
            },
        }
    }
    #[test]
    fn lod_distance_quality_force_and_cull() {
        let levels = [0.4, 0.08, 0.01].map(|v| {
            Value::Struct(Fields(vec![(
                "screenRelativeHeight".into(),
                Value::Float(v),
            )]))
        });
        let mut f = Fields(vec![("m_Size".into(), Value::Float(2.))]);
        let project = Projection::new(&view(false), &Fields::default());
        let at = |z| Mat4::from_translation(-Vec3::Z * z);
        assert_eq!(project.select(&f, at(2.), &levels), Some(0));
        assert_eq!(project.select(&f, at(8.), &levels), Some(1));
        assert_eq!(project.select(&f, at(50.), &levels), Some(2));
        assert_eq!(project.select(&f, at(120.), &levels), Some(3));
        let ortho = Projection::new(&view(true), &Fields::default());
        assert_eq!(
            ortho.select(&f, at(2.), &levels),
            ortho.select(&f, at(50.), &levels)
        );
        let low = Projection::new(
            &view(false),
            &Fields(vec![
                ("lodBias".into(), Value::Float(0.5)),
                ("maximumLODLevel".into(), Value::Int(1)),
            ]),
        );
        assert_eq!(low.select(&f, at(0.1), &levels), Some(1));
        assert_eq!(low.select(&f, at(8.), &levels), Some(2));
        f.0.push(("crysirror:forcedLOD".into(), Value::Int(0)));
        assert_eq!(low.select(&f, at(120.), &levels), Some(0));
        f.0.last_mut().unwrap().1 = Value::Int(-1);
        assert_eq!(low.select(&f, at(120.), &levels), Some(3));
    }
    #[test]
    fn clip_preserves_intersecting_and_rotated_bounds() {
        let projection = view(false).projection;
        let test = |x, z| {
            outside(
                projection
                    * Mat4::from_translation(Vec3::new(x, 0., z))
                    * Mat4::from_rotation_y(0.7),
                (Vec3::ZERO, Vec3::ONE),
            )
        };
        assert!(test(0., 4.) && test(20., -5.) && test(0., -110.));
        assert!(!test(5.5, -5.) && !test(0., -0.2));
    }
    #[test]
    #[ignore = "requires the read-only 2018.2 title map"]
    fn installed_lod_selection() -> Result<()> {
        use crate::native::session;
        use crysirror_core::{
            path::{Mount, VfsPath},
            state::ClientId,
        };
        let modules = std::path::PathBuf::from(
            std::env::var_os("UNITY_MODULES_2018").context("UNITY_MODULES_2018")?,
        );
        let e = session::empty_engine("2018.2.21f1", [1920, 1080]);
        session::mount_test_assets(&e, &modules, "lod-map")?;
        let mut files = e.files()?;
        let file = files.player_file("level3")?;
        fn transform(f: &Fields) -> Mat4 {
            let v = |key| f.components(key).unwrap();
            Mat4::from_scale_rotation_translation(
                Vec3::from_slice(&v("m_LocalScale")),
                glam::Quat::from_slice(&v("m_LocalRotation")),
                Vec3::from_slice(&v("m_LocalPosition")),
            )
        }
        let chain = |file, mut id| -> Result<Mat4> {
            let mut m = Mat4::IDENTITY;
            for _ in 0..100 {
                if id == 0 {
                    return Ok(m);
                }
                let f = files.decode(Source { file, path_id: id })?;
                m = transform(&f) * m;
                id = f.pptr("m_Father").context("transform parent")?.path_id;
            }
            anyhow::bail!("transform cycle")
        };
        let eye = chain(file, 83)?.w_axis.truncate();
        let cam = files.decode(Source { file, path_id: 91 })?;
        let fov = cam.float("field of view").context("camera FOV")? as f32;
        let manager = files.player_file("globalgamemanagers")?;
        let find = |class| {
            files.files[manager]
                .file
                .objects
                .iter()
                .find(|o| o.class_id == class)
                .unwrap()
                .path_id
        };
        let graphics = files.decode(Source {
            file: manager,
            path_id: find(30),
        })?;
        let quality = files.decode(Source {
            file: manager,
            path_id: find(47),
        })?;
        let Value::Struct(level) = &quality.array("m_QualitySettings").unwrap()
            [quality.int("m_CurrentQuality").unwrap() as usize]
        else {
            panic!()
        };
        eprintln!("anisotropic {:?}", level.int("anisotropicTextures"));
        let mut v = view(false);
        v.world_to_camera = Mat4::from_translation(-eye);
        v.projection = Mat4::perspective_rh_gl(fov.to_radians(), 16. / 9., 0.1, 5000.);
        let projection = Projection::new(&v, level);
        eprintln!(
            "static eye {eye:?} fov {fov} lodBias {:?} linear lights {:?}",
            level.float("lodBias"),
            graphics.bool("m_LightsUseLinearIntensity")
        );
        let path = VfsPath::new(Mount::Asset, "abdata/map/scene/map_title.unity3d")?;
        let qa = std::env::temp_dir().join(format!("crysirror-lod-{}", std::process::id()));
        let mut vfs =
            crysirror_runtime::vfs::DiskVfs::new(modules.parent().unwrap().parent().unwrap(), &qa)?;
        vfs.register(ClientId(1), "unity", "lod")?;
        let bundle = crate::bundle::Bundle::open(vfs.storage(ClientId(1))?.open_asset(&path)?)?;
        let idx = files.open_bundle(&path, bundle)?;
        let file = files.bundles[idx].files[1];
        let objects = &files.files[file].file.objects;
        let mut transforms = std::collections::HashMap::new();
        for o in objects.iter().filter(|o| o.class_id == 4) {
            let f = files.decode(Source {
                file,
                path_id: o.path_id,
            })?;
            transforms.insert(
                f.pptr("m_GameObject").unwrap().path_id,
                (transform(&f), f.pptr("m_Father").unwrap().path_id),
            );
        }
        let mut members = HashSet::new();
        let mut selected = HashSet::new();
        let mut groups = 0;
        for o in objects.iter().filter(|o| o.class_id == 205) {
            let group = files.decode(Source {
                file,
                path_id: o.path_id,
            })?;
            let (mut world, mut parent) = transforms[&group.pptr("m_GameObject").unwrap().path_id];
            for _ in 0..100 {
                if parent == 0 {
                    break;
                }
                let f = files.decode(Source {
                    file,
                    path_id: parent,
                })?;
                world = transform(&f) * world;
                parent = f.pptr("m_Father").unwrap().path_id;
            }
            classify(
                &group,
                world,
                &projection,
                |ptr| {
                    objects
                        .iter()
                        .find(|x| x.path_id == ptr.path_id)
                        .map(|x| (ptr.path_id as i32, x.class_id))
                },
                &mut members,
                &mut selected,
            );
            groups += 1;
        }
        eprintln!(
            "{groups} groups, {} mesh members, {} selected at authored camera",
            members.len(),
            selected.len()
        );
        assert_eq!((groups, members.len()), (118, 267));
        assert_eq!(selected.len(), 115);
        Ok(())
    }
}
