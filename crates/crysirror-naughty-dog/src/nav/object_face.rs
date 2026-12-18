// SPDX-License-Identifier: MPL-2.0
//! Ordinary parentless GameObject NAV probe (F7F60 → 2BE310).
//! Select the installed NAV face and project the verified upright convex AABB.
//! The caller owns the row lease; these results are not an obstacle census.

use super::{
    NavMesh, Navigation, ObjectPolygonMark, POLY_BLOCKED, POLY_LINK,
    local_contact::ResidentContactMesh,
};
use crate::mesh::Loaded;
use glam::{Vec2, Vec3};
use std::sync::Arc;

const RADIUS: f32 = 0.5;
const HEIGHT: f32 = 2.;
const ACCEPT_GUARD: f32 = 0.001; // 2BB7C0 toc -32452

#[derive(Clone, Debug)]
pub(super) struct ObjectFaceGrid {
    extent: Vec3,
    minimum: Vec3,
    inverse_cell: Vec3,
    dimensions: [usize; 3],
    stride: usize,
    bytes: Arc<[u8]>,
}

/// An exact supported query can be empty. An unsupported/underdetermined
/// query must not be converted to a no-hit instruction for a live row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ObjectFaceProbe {
    Unsupported,
    Miss,
    Hit(ObjectFaceHit),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectFaceHit {
    pub(crate) resident: ResidentContactMesh,
    pub(crate) face: usize,
    pub(crate) point: Vec3,
}

impl ObjectFaceGrid {
    pub(super) fn read(package: &Loaded, offset: usize, mesh: &NavMesh) -> Option<Self> {
        // The UC3 header (`super::NAV_MAGIC`) places no grid at these offsets.
        if mesh.parent.is_some() || mesh.polys.is_empty() || mesh.polys.len() > 255 || package.u32(offset).ok()? == super::NAV_MAGIC {
            return None;
        }
        let vec3 = |o| {
            Some(Vec3::new(
                package.f32(o).ok()?,
                package.f32(o + 4).ok()?,
                package.f32(o + 8).ok()?,
            ))
        };
        // 191C48/188C58 use +50/+60 (translation/quaternion).
        // Do not accept moving or externally mounted transforms here.
        if vec3(offset + 80)? != Vec3::ZERO
            || package.f32(offset + 92).ok()? != 0.
            || vec3(offset + 96)? != Vec3::ZERO
            || package.f32(offset + 108).ok()? != 1.
        {
            return None;
        }
        let extent = vec3(offset + 32)?;
        let grid = package.ptr(offset + 60).ok()?;
        let minimum = vec3(grid)?;
        let inverse_cell = vec3(grid + 32)?;
        let field = |at| package.u16(grid + at).map(usize::from).ok();
        let dimensions = [field(48)?, field(50)?, field(52)?];
        let stride = field(56)?;
        if !mesh.origin.is_finite()
            || !extent.is_finite()
            || extent.min_element() < 0.
            || !minimum.is_finite()
            || !inverse_cell.is_finite()
            || inverse_cell.min_element() <= 0.
            || dimensions.contains(&0)
            || field(54)? != mesh.polys.len()
            || stride != mesh.polys.len().div_ceil(8)
        {
            return None;
        }
        let length = dimensions
            .iter()
            .try_fold(stride, |acc, &n| acc.checked_mul(n))?;
        // Independently bound the subset: do not allocate or scan a
        // differently encoded/pathological asset as a shape grid.
        let allocation = package.u32(grid + 60).ok()? as usize;
        if allocation < length || allocation > 1 << 20 {
            return None;
        }
        let base = package.ptr(grid + 64).ok()?;
        let allocated = package.data.get(base..base.checked_add(allocation)?)?;
        // 8D2C88 indexes only dimension × stride. Some stock lookup
        // assets carry extra zero allocation bytes beyond those cells
        // (87E3AC62 has 246 allocated, 240 addressed).
        if allocated[length..].iter().any(|&byte| byte != 0) {
            return None;
        }
        let bytes = allocated[..length].into();
        Some(Self {
            extent,
            minimum,
            inverse_cell,
            dimensions,
            stride,
            bytes,
        })
    }

    fn broad(&self, point: Vec3) -> bool {
        // 2BB7C0 FSEL supplies the greater of the two distances.
        // 2B7BB0 is a component-wise world/frame bound here.
        point
            .abs()
            .cmple(self.extent + Vec3::splat(HEIGHT.max(RADIUS)))
            .all()
    }

    fn candidates(&self, point: Vec3) -> [u8; 32] {
        let centre = point - self.minimum;
        let axis_bin = |value: f32, i: usize| {
            (value * self.inverse_cell[i]).clamp(0., (self.dimensions[i] - 1) as f32) as usize
        };
        let mut lo: [usize; 3] = std::array::from_fn(|i| axis_bin(centre[i] - RADIUS, i));
        let mut hi: [usize; 3] = std::array::from_fn(|i| axis_bin(centre[i] + RADIUS, i));
        let [nx, ny, nz] = self.dimensions;
        let mut bits = [0u8; 32];
        loop {
            for y in lo[1]..=hi[1] {
                for z in lo[2]..=hi[2] {
                    for x in lo[0]..=hi[0] {
                        let at = self.stride * (x + nx * (z + nz * y));
                        for (dst, &src) in bits.iter_mut().zip(&self.bytes[at..at + self.stride]) {
                            *dst |= src;
                        }
                    }
                }
            }
            // 8D3BE0 expands only when the native candidate mask is
            // empty, *before* 2B8FC0 filters blocked polygons.
            if bits.iter().any(|&b| b != 0) || (lo == [0; 3] && hi == [nx - 1, ny - 1, nz - 1]) {
                return bits;
            }
            for i in 0..3 {
                lo[i] = lo[i].saturating_sub(1);
                hi[i] = (hi[i] + 1).min(self.dimensions[i] - 1);
            }
        }
    }

    /// 8D3570 -> 8D32BC -> 8D2C88 uses one clamped point cell.
    /// Unlike nearest(), there is no radius neighbourhood or expand
    /// fallback. 2B8748 selects a containing polygon using its raw
    /// vertex Y span, not the projected slope or closest edge.
    fn npc_point_face(&self, mesh: &NavMesh, point: Vec3) -> Result<Option<usize>, ()> {
        if !point.is_finite() { return Err(()); }
        let centre = (point - self.minimum) * self.inverse_cell;
        if !centre.is_finite() { return Err(()); }
        let [nx, ny, nz] = self.dimensions;
        let x = centre.x.clamp(0., (nx - 1) as f32) as usize;
        let y = centre.y.clamp(0., (ny - 1) as f32) as usize;
        let z = centre.z.clamp(0., (nz - 1) as f32) as usize;
        let at = self.stride * (x + nx * (z + nz * y));
        let masks = &self.bytes[at..at + self.stride];
        let mut best = None;
        let mut distance = HEIGHT;
        for (i, poly) in mesh.polys.iter().enumerate() {
            if masks[i / 8] & (0x80 >> (i % 8)) == 0 || poly.flags & POLY_BLOCKED != 0 {
                continue;
            }
            let vertices = poly.vertices;
            if vertices.iter().any(|v| !v.is_finite()) { return Err(()); }
            let mut outside = false;
            for k in 0..4 {
                let a = vertices[k];
                let b = vertices[(k + 1) % 4];
                if a == b { continue; }
                if perpendicular(b - a, point - b) > 0. {
                    outside = true;
                    break;
                }
            }
            if outside { continue; }
            let (low, high) = vertices.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l,h), v|
                (l.min(v.y), h.max(v.y)));
            let next = (low - point.y).max(point.y - high).max(0.);
            if next < distance {
                best = Some(i);
                distance = next;
            }
        }
        Ok(best)
    }

    fn nearest(
        &self,
        mesh: &NavMesh,
        point: Vec3,
        own: Option<usize>,
        reject_all_outside: bool,
    ) -> Result<Option<(usize, Vec3)>, ()> {
        if !self.broad(point) {
            return Ok(None);
        }
        let bits = self.candidates(point);
        let mut best: Option<(f32, usize, Vec3)> = None;
        let mut other = f32::INFINITY;
        let mut all_outside = reject_all_outside;
        for (i, poly) in mesh.polys.iter().enumerate() {
            if bits[i / 8] & (0x80 >> (i % 8)) == 0
                || (poly.flags & POLY_BLOCKED != 0 && own != Some(i))
            {
                continue;
            }
            let vertices = poly.vertices.get(..poly.count).ok_or(())?;
            let projected = projected_point(vertices, point).ok_or(())?;
            let distance = sample_cost(projected, point);
            if !distance.is_finite() {
                return Err(());
            }
            if all_outside {
                // 2BB6D0 translates the local candidate back to
                // world before 2BB9C8–2BB9D4 apply both aperture tests.
                // If *every* candidate fails, uncertainty about which
                // one local VMX chose cannot affect this resident.
                let delta = (projected + mesh.origin) - (point + mesh.origin);
                all_outside = horizontal_squared(delta) > RADIUS.mul_add(RADIUS, ACCEPT_GUARD)
                    || delta.y.abs() > HEIGHT + ACCEPT_GUARD;
            }
            if best.is_none_or(|old| distance < old.0) {
                if let Some(old) = best {
                    other = old.0;
                }
                best = Some((distance, i, projected));
            } else {
                other = other.min(distance);
            }
        }
        let Some((distance, face, projected)) = best else {
            return Ok(None);
        };
        // VMX uses an approximate reciprocal/rsqrt. Do not claim a
        // particular winner for almost-equal interior/edge projections.
        // A one-millimetre move to either side is independently tested.
        let resolution = 8. * f32::EPSILON * point.abs().max_element().max(distance).max(1.);
        if other - distance <= resolution {
            return if all_outside { Ok(None) } else { Err(()) };
        }
        Ok(Some((face, projected)))
    }
}

fn perpendicular(a: Vec3, b: Vec3) -> f32 {
    a.x * b.z - a.z * b.x
}

fn horizontal_squared(a: Vec3) -> f32 {
    a.x.mul_add(a.x, a.z * a.z)
}

fn sample_cost(projected: Vec3, point: Vec3) -> f32 {
    let delta = projected - point;
    horizontal_squared(delta).sqrt() + delta.y.abs()
}

fn projected_point(vertices: &[Vec3], point: Vec3) -> Option<Vec3> {
    if !(3..=4).contains(&vertices.len()) || vertices.iter().any(|v| !v.is_finite()) {
        return None;
    }
    let mut nearest: Option<(f32, Vec3)> = None;
    // 2B8CE8: outside the face, examine only violated clockwise XZ
    // edges. The edge parameter is projected in 3D (1B2380), not XZ.
    for i in 0..vertices.len() {
        let a = vertices[i];
        let edge = vertices[(i + 1) % vertices.len()] - a;
        let offset = point - a;
        if perpendicular(edge, offset) <= 0. {
            continue;
        }
        let parameter =
            (edge.dot(offset) / edge.length_squared().max(f32::MIN_POSITIVE)).clamp(0., 1.);
        let projected = a + edge * parameter;
        let cost = sample_cost(projected, point);
        if nearest.is_none_or(|old| cost < old.0) {
            nearest = Some((cost, projected));
        }
    }
    if let Some((_, p)) = nearest {
        return Some(p);
    }

    // 2B8494: plane height at the same XZ, on the correct triangle of
    // the shorter 3D diagonal when the native face is a quad.
    let [mut a, mut b, mut c] = [vertices[0], vertices[1], vertices[2]];
    if let Some(mut d) = vertices.get(3).copied() {
        if (d - b).length_squared() < (c - a).length_squared() {
            [a, b, c, d] = [b, c, d, a];
        }
        if perpendicular(c - a, point - a) < 0. {
            [b, c] = [c, d];
        }
    }
    let normal = (b - a).cross(c - a);
    if normal.y.abs() <= f32::EPSILON {
        return None;
    }
    let relative = point - a;
    let y = a.y - (normal.x * relative.x + normal.z * relative.z) / normal.y;
    y.is_finite().then_some(Vec3::new(point.x, y, point.z))
}

/// Private 2AE400 selection. A physical miss does not detach the
/// selected resident. A supported cold acquisition miss does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OrdinaryNpcAttachment {
    pub(crate) resident: Option<ResidentContactMesh>,
    pub(crate) face: Option<usize>,
    pub(crate) face_policy: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectFootprint {
    pub(crate) hit: ObjectFaceHit,
    pub(crate) offsets: [Vec2; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ObjectFootprintProbe {
    Unsupported,
    Miss,
    Hit(ObjectFootprint),
}

impl Navigation {
    pub(crate) fn ordinary_object_footprint(
        &self,
        anchor: Vec3,
        own: Option<ObjectPolygonMark>,
        box_: crate::ground::ObjectNavBounds,
    ) -> ObjectFootprintProbe {
        if self.meshes.is_empty()
            || own.is_some_and(|mark| self.contact_resident(mark.mesh_index) != Some(mark.mesh))
        {
            return ObjectFootprintProbe::Unsupported;
        }
        let hit = match self.ordinary_object_face(anchor, 0, own) {
            ObjectFaceProbe::Hit(hit) => hit,
            ObjectFaceProbe::Miss => return ObjectFootprintProbe::Miss,
            ObjectFaceProbe::Unsupported => return ObjectFootprintProbe::Unsupported,
        };
        let resident = self.meshes.iter().enumerate()
            .find(|(i, _)| self.contact_resident(*i) == Some(hit.resident));
        let Some(face) = resident.and_then(|(_, mesh)| mesh.polys.get(hit.face)) else {
            return ObjectFootprintProbe::Unsupported;
        };
        if face.flags & (POLY_LINK | 0x40) != 0 {
            // F7F60 copies pre-link bit14 to the row. Its alternate
            // grid binding is not the proven single-face path here.
            return ObjectFootprintProbe::Unsupported;
        }
        let frame = box_.reference;
        let x = frame.x_axis.truncate();
        let y = frame.y_axis.truncate();
        let z = frame.z_axis.truncate();
        if !frame.is_finite() || !box_.lo.is_finite() || !box_.hi.is_finite()
            || (x.cross(y) - z).abs().max_element() > 2e-6
            || (x.length_squared() - 1.).abs() > 2e-6
            || (z.length_squared() - 1.).abs() > 2e-6
            || !box_.lo.cmple(box_.hi).all()
            // Authored door angles include sub-microradian quaternion
            // residue. Deliberately exclude real pitch, roll and upside down.
            || (y - Vec3::Y).abs().max_element() > 2e-6
            || frame.x_axis.y.abs().max(frame.z_axis.y.abs()) > 2e-6
        {
            return ObjectFootprintProbe::Unsupported;
        }
        let span = box_.hi - box_.lo;
        let midpoint = span.mul_add(Vec3::splat(0.5), box_.lo);
        // Minimum full extent, not half extent, from F7F60's TOC.
        let half = span.abs().max(Vec3::splat(f32::from_bits(0x3e80_8312))) * 0.5;
        let lo = midpoint - half;
        let hi = midpoint + half;
        // AFF490's +Y entries [2,6,7,3]. 32FFC transforms current
        // reference-space corners; 2AB6A0 stores row-relative X and Z.
        let corners = [
            Vec3::new(lo.x, hi.y, lo.z), Vec3::new(lo.x, hi.y, hi.z),
            Vec3::new(hi.x, hi.y, hi.z), Vec3::new(hi.x, hi.y, lo.z),
        ];
        let offsets = corners.map(|corner| {
            let d = frame.transform_point3(corner) - anchor;
            Vec2::new(d.x, d.z)
        });
        if offsets.iter().any(|p| !p.is_finite()) {
            return ObjectFootprintProbe::Unsupported;
        }
        ObjectFootprintProbe::Hit(ObjectFootprint { hit, offsets })
    }

    /// F7F60's default parent filter is zero in the verified native
    /// controls. A filtered/attached object is outside this API.
    /// The own argument is the live object's existing +280 lease, not
    /// the face under its current location or an exemption by SID.
    pub(crate) fn ordinary_object_face(
        &self,
        origin: Vec3,
        parent_filter: u32,
        own: Option<ObjectPolygonMark>,
    ) -> ObjectFaceProbe {
        if parent_filter != 0 { return ObjectFaceProbe::Unsupported; }
        self.closest_authored_static_face(origin, own, false)
    }

    /// Same 2BB7C0 broad selector, in the independently supported
    /// identity-mesh space. This selects the resident, not the +4 face.
    fn closest_authored_static_face(&self, origin: Vec3, own: Option<ObjectPolygonMark>,
        reject_all_outside: bool) -> ObjectFaceProbe {
        if !origin.is_finite() { return ObjectFaceProbe::Unsupported; }
        let mut best: Option<(f32, ObjectFaceHit)> = None;
        let mut runner_up = f32::INFINITY;
        for (index, mesh) in self.meshes.iter().enumerate() {
            // Original per-mesh +4C filter equals the object's +272;
            // only zero-parent objects are accepted by this function.
            if mesh.parent.is_some() || mesh.polys.is_empty() {
                continue;
            }
            let Some(resident) = self.contact_resident(index) else {
                return ObjectFaceProbe::Unsupported;
            };
            let Some(grid) = self.object_face_grids.get(&resident) else {
                return ObjectFaceProbe::Unsupported;
            };
            let own = own
                .filter(|mark| mark.mesh_index == index && mark.mesh == resident)
                .map(|mark| mark.polygon);
            let (face, local) = match grid.nearest(mesh, origin - mesh.origin, own, reject_all_outside) {
                Ok(Some(hit)) => hit,
                Ok(None) => continue,
                Err(()) => return ObjectFaceProbe::Unsupported,
            };
            let point = local + mesh.origin;
            let delta = point - origin;
            let hsq = horizontal_squared(delta);
            let height = delta.y.abs();
            // Check the selected local candidate, never silently
            // replace it with a different candidate passing the limits.
            if hsq > RADIUS.mul_add(RADIUS, ACCEPT_GUARD) || height > HEIGHT + ACCEPT_GUARD {
                continue;
            }
            if mesh.polys[face].flags & POLY_LINK != 0 {
                // Native adds a connected-link penalty; that traverses
                // resident pointers, not just the static link flags.
                return ObjectFaceProbe::Unsupported;
            }
            let score = hsq.mul_add(64., height * height);
            if best.is_none_or(|old| score < old.0) {
                if let Some(old) = best {
                    runner_up = old.0;
                }
                best = Some((
                    score,
                    ObjectFaceHit {
                        resident,
                        face,
                        point,
                    },
                ));
            } else {
                runner_up = runner_up.min(score);
            }
        }
        match best {
            Some((s, _)) if runner_up - s <= 8. * f32::EPSILON * s.max(1.) => {
                ObjectFaceProbe::Unsupported
            }
            Some((_, hit)) => ObjectFaceProbe::Hit(hit),
            None => ObjectFaceProbe::Miss,
        }
    }
}

impl Navigation {
    /// Drake 57E4E0 calls the exact 2C0334/2BB7C0 selector with
    /// parent filter -1. There is no NPC private-face or path query,
    /// polygon exemption, or nearest-nav fallback in this lane.
    pub(crate) fn ordinary_player_nav_face(&self, root: Vec3) -> ObjectFaceProbe {
        if self.meshes.is_empty() || self.meshes.iter().any(|m| m.parent.is_some()) {
            return ObjectFaceProbe::Unsupported;
        }
        self.closest_authored_static_face(root, None, true)
    }

    #[cfg(test)]
    pub(crate) fn player_camera_identity_reference(&self, resident: ResidentContactMesh) -> bool {
        // ObjectFaceGrid::read refuses every non-identity +50/+60
        // reference. A NAV polygon origin is not that reference.
        self.object_face_grids.contains_key(&resident)
            && (0..self.meshes.len()).any(|i| self.contact_resident(i) == Some(resident))
    }

    pub(crate) fn ordinary_npc_attachment(
        &self,
        reference: Vec3,
        physical: Vec3,
        held: Option<ResidentContactMesh>,
    ) -> Option<OrdinaryNpcAttachment> {
        if !reference.is_finite() || !physical.is_finite() || self.meshes.is_empty() { return None; }
        let resident = match held {
            Some(live) => live,
            None => {
                // NPC Nav+20=-1 considers all runtime residents, not an
                // object's explicit parent=0 filter. Do not ignore an
                // unmodelled parent transform or return a false miss.
                if self.meshes.iter().any(|m| m.parent.is_some()) { return None; }
                // A foreign resident's ambiguous *unusable* edge cannot
                // veto a valid later candidate. The actual private point
                // face and any eligible near-tie remain independent.
                match self.closest_authored_static_face(reference, None, true) {
                    ObjectFaceProbe::Hit(hit) => hit.resident,
                    ObjectFaceProbe::Miss => return Some(OrdinaryNpcAttachment {
                        resident: None, face: None, face_policy: None,
                    }),
                    ObjectFaceProbe::Unsupported => return None,
                }
            }
        };
        let i = self.meshes.iter().enumerate().find_map(|(i,_)|
            (self.contact_resident(i) == Some(resident)).then_some(i))?;
        let mesh = &self.meshes[i];
        let grid = self.object_face_grids.get(&resident)?;
        let face = grid.npc_point_face(mesh, physical - mesh.origin).ok()?;
        // 2B740C is a real link transfer, not the broad-search winner
        // or Navigation's precomputed nearest-link approximation.
        if face.is_some_and(|f| mesh.polys[f].flags & POLY_LINK != 0) { return None; }
        let face_policy = face.map(|f| mesh.polys[f].flags & 0x40 != 0);
        Some(OrdinaryNpcAttachment { resident: Some(resident), face, face_policy })
    }
}

#[cfg(all(test, feature = "runtime"))]
mod tests {
    use super::*;
    use crate::adapter::tests::installed_archive;
    use anyhow::{Context, Result};
    use crysirror_core::vfs::VfsProvider;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Reference {
        area: String,
        mesh: String,
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        case: String,
        xyz: [f32; 3],
        marks: Vec<usize>,
        own: Option<usize>,
        all: bool,
        tag: u32,
        result: Option<Expected>,
        trace: Vec<NativeStep>,
    }

    #[derive(Deserialize)]
    struct Expected {
        mesh: String,
        face: usize,
        point: [f32; 3],
    }

    #[derive(Deserialize)]
    struct NativeStep {
        mesh: String,
        bins: Vec<usize>,
    }

    #[test]
    #[ignore = "uses installed BCAS20097 NAV, isolated host selector only"]
    fn installed_object_nav_face_uses_authored_cells_and_exact_mark_owner() -> Result<()> {
        let table: Vec<Reference> = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/nd-object-nav-selector.json"
        )))?;
        let disk = installed_archive("object-nav-face", "pak22.psarc")?;
        let mut compared = 0;
        let mut raw_masks = 0;
        let mut unresolved_seams = 0;
        for row in table {
            let retail = Loaded::read(disk.open(&row.area)?.as_ref(), 128 << 20)?;
            let key = u32::from_str_radix(&row.mesh, 16)?;
            let offset = retail
                .directory
                .items
                .iter()
                .find_map(|i| {
                    let at = i.payload_offset as usize;
                    (i.kind == "NAV_MESH_1" && retail.u32(at + 72).ok() == Some(key)).then_some(at)
                })
                .context("native NAV mesh")?;
            let complete = {
                let mut nav = Navigation::default();
                nav.add_package(&retail, &retail.directory)?;
                nav
            };
            let mut subset = Navigation::default();
            let mesh = NavMesh::read(&retail, offset)?;
            let grid = ObjectFaceGrid::read(&retail, offset, &mesh).context("native cell grid")?;
            subset.add(mesh);
            subset
                .object_face_grids
                .insert(subset.contact_resident(0).unwrap(), grid.clone());
            for c in row.cases {
                let mut nav = if c.all {
                    complete.clone()
                } else {
                    subset.clone()
                };
                let index = nav.meshes.iter().position(|m| m.id == key).unwrap();
                let point = Vec3::from_array(c.xyz);
                let own = c.own.map(|f| {
                    let owned = nav
                        .mark_polygon_for_object(point)
                        .expect("owned flag in installed fixture");
                    assert_eq!((owned.mesh_index, owned.polygon), (index, f));
                    owned
                });
                for poly in c.marks {
                    nav.meshes[index].polys[poly].flags |= POLY_BLOCKED;
                }
                if !c.all && c.tag == 0 {
                    let actual = point - nav.meshes[index].origin;
                    assert_eq!(grid.broad(actual), !c.trace.is_empty(), "{}", c.case);
                }
                for trace in c.trace {
                    let mesh_id = u32::from_str_radix(&trace.mesh, 16)?;
                    let mi = nav.meshes.iter().position(|m| m.id == mesh_id).unwrap();
                    let ri = nav.contact_resident(mi).context("resident mesh")?;
                    let grid = nav
                        .object_face_grids
                        .get(&ri)
                        .with_context(|| format!("asset grid {}", trace.mesh))?;
                    let bits = grid.candidates(point - nav.meshes[mi].origin);
                    let got: Vec<_> = (0..256)
                        .filter(|i| bits[i / 8] & (0x80 >> (i % 8)) != 0)
                        .collect();
                    assert_eq!(got, trace.bins, "{} raw 8D3BE0 mask", c.case);
                    raw_masks += 1;
                }
                let observed = nav.ordinary_object_face(point, c.tag, own);
                if c.tag != 0 {
                    assert!(c.result.is_none());
                    assert_eq!(
                        observed,
                        ObjectFaceProbe::Unsupported,
                        "filter outside host admission"
                    );
                    continue;
                }
                match (observed, c.result) {
                    (ObjectFaceProbe::Hit(hit), Some(exp)) => {
                        assert_eq!(
                            hit.resident.mesh,
                            u32::from_str_radix(&exp.mesh, 16)?,
                            "{} {:?}",
                            c.case,
                            c.xyz
                        );
                        assert_eq!(hit.face, exp.face, "{} {:?}", c.case, c.xyz);
                        assert!(
                            (hit.point - Vec3::from_array(exp.point))
                                .abs()
                                .max_element()
                                < 2e-5,
                            "{} {:?} {:?}",
                            c.case,
                            hit.point,
                            exp.point
                        );
                    }
                    (ObjectFaceProbe::Miss, None) => {}
                    (ObjectFaceProbe::Unsupported, Some(_))
                        if c.case.starts_with("edge")
                            && c.case.ends_with("-step0.0")
                            && !c.case.contains("-255-") =>
                    {
                        unresolved_seams += 1;
                        continue;
                    }
                    (got, expected) => anyhow::bail!(
                        "{} {:?}: {got:?} expected {:?}",
                        c.case,
                        c.xyz,
                        expected.map(|e| (e.mesh, e.face, e.point))
                    ),
                }
                compared += 1;
                if let Some(old) = own {
                    // The temporary exemption has not altered the mark.
                    // A reloaded same-SID asset treats the old mark as foreign.
                    assert_ne!(nav.meshes[index].polys[old.polygon].flags & POLY_BLOCKED, 0);
                    let new = nav.clone();
                    let expected = new.ordinary_object_face(point, 0, None);
                    assert_eq!(new.ordinary_object_face(point, 0, Some(old)), expected);
                    assert_ne!(new.contact_resident(index).unwrap(), old.mesh);
                    assert!(
                        matches!(expected, ObjectFaceProbe::Hit(hit) if hit.face != old.polygon)
                    );
                }
            }
            let mut no_lookup = Navigation::default();
            no_lookup.add(subset.meshes[0].clone());
            assert_eq!(
                no_lookup.ordinary_object_face(Vec3::ZERO, 0, None),
                ObjectFaceProbe::Unsupported
            );
        }
        assert_eq!(compared + unresolved_seams, 114);
        assert!(
            compared >= 110 && raw_masks >= 100 && unresolved_seams >= 2,
            "{compared} reruns, {raw_masks} exact masks, {unresolved_seams} exact seams"
        );
        Ok(())
    }
}
