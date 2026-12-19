// SPDX-License-Identifier: MPL-2.0
//! Original ProcessNpc target capsule definitions. These are joint-attached
//! shapes, not the actor's floor probe, navigation radius or a damage result.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use crysirror_physics::{Shape, ShapeQuery, SurfaceHit, decompose_transform};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;

pub(crate) const MODULE: &str = "characters-collision-settings";
const EXPORT_KIND: u32 = 0xa789_b866;
const CLASS: u32 = 0x60ca_c496;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Capsule {
    pub(crate) target: u32,
    pub(crate) group: u32,
    pub(crate) offset: Vec3,
    pub(crate) rotation: Quat,
    pub(crate) radius: f32,
    pub(crate) axis_length: f32,
}

impl Capsule {
    /// 3b2794..3b289c -> 56a20..56a6c -> 6853e0 constructs
    /// half-extents (radius, radius + length/2, radius). The supplied
    /// frame must be the original virtual locator in the live actor pose;
    /// substituting a name-matched bare bone is wrong for some targets.
    #[allow(dead_code)]
    pub(crate) fn endpoints(self, target: Mat4) -> Option<(Vec3, Vec3)> {
        if !target.is_finite() { return None; }
        let center = target.transform_point3(self.offset);
        let axis = target.transform_vector3(self.rotation * (Vec3::Y * (self.axis_length * 0.5)));
        (center.is_finite() && axis.is_finite()).then_some((center-axis, center+axis))
    }

    /// Place the original orthonormal virtual-locator frame and capsule
    /// in the common physics query. These rows are native world-unit
    /// radii; don't turn a scaled/unsupported skeleton into a false hit.
    fn query(self, virtual_locator: Mat4, extra_radius: f32) -> Result<ShapeQuery> {
        let local = Mat4::from_rotation_translation(self.rotation, self.offset);
        let (pose, scale) = decompose_transform(virtual_locator * local)?;
        ensure!(scale.abs_diff_eq(Vec3::ONE, 1e-4), "scaled UC1 target frame");
        let radius = self.radius + extra_radius;
        let shape = if self.axis_length == 0.0 { Shape::Ball { radius } } else {
            Shape::Capsule { radius, half_height: self.axis_length * 0.5 }
        };
        ShapeQuery::new(&shape, pose)
    }
}

/// The original authored row is retained, including a distinct group
/// and duplicate target id. A geometry result is not gameplay damage.
pub(crate) struct PosedContact {
    pub(crate) row: usize,
    pub(crate) target: u32,
    pub(crate) group: u32,
    pub(crate) surface: SurfaceHit,
}

/// Query only against the caller's exact, current actor pose. A missing
/// joint or malformed pose is an unsupported query, not evidence of a miss.
/// Obstructions are handled by the caller's already resolved surface limit.
#[allow(dead_code)] // Producer of live gameplay contact is separate.
pub(crate) fn cast_posed(rows: &[Capsule], origin: Vec3, direction: Vec3, limit: f32,
    mut joint_frame: impl FnMut(&str) -> Option<Mat4>) -> Result<Option<PosedContact>>
{
    ensure!(origin.is_finite() && limit.is_finite() && limit >= 0., "invalid UC1 target query");
    let direction = direction.try_normalize().context("unusable UC1 target ray direction")?;
    let mut best: Option<PosedContact> = None;
    for (row, shape) in rows.iter().copied().enumerate() {
        let (joint, offset) = stock_target_mount(shape.target).context("unmapped UC1 target locator")?;
        let frame = joint_frame(joint).context("unavailable UC1 posed joint")? * offset;
        let max = best.as_ref().map_or(limit, |hit| hit.surface.distance);
        if let Some(surface) = shape.query(frame, 0.)?.ray_from_outside(origin, direction, max, false)
            && best.as_ref().is_none_or(|old| surface.distance < old.surface.distance)
        {
            best = Some(PosedContact { row, target: shape.target, group: shape.group, surface });
        }
    }
    Ok(best)
}

/// Certify a miss even when the exact native treatment of the source
/// locator's animated scale is not translated. Bounds contain both a
/// rigid target and one transformed by the entire measured affine
/// locator. The result never authorizes a contact or damage.
pub(crate) fn clears_posed_capsule_envelopes(rows:&[Capsule], start:Vec3, delta:Vec3,
    joint_frame:impl FnMut(&str)->Option<Mat4>) -> Result<bool>
{
    clears_posed_capsule_envelopes_for_sphere(rows,start,delta,0.,joint_frame)
}

/// The conservative target envelope is enlarged by the *incoming*
/// sphere radius in world units. This stays separate from the stock
/// aim-correction margin and from choosing a positive contact result.
pub(crate) fn clears_posed_capsule_envelopes_for_sphere(rows:&[Capsule], start:Vec3, delta:Vec3,
    incoming_radius:f32,mut joint_frame:impl FnMut(&str)->Option<Mat4>) -> Result<bool>
{
    ensure!(start.is_finite() && delta.is_finite() && incoming_radius.is_finite() && incoming_radius>=0.,
        "invalid UC1 target envelope segment");
    let (start,delta)=(start.as_dvec3(),delta.as_dvec3());
    let length2=delta.length_squared();
    let margin=1.+64.*f64::from(f32::EPSILON);
    for row in rows {
        let (joint, mount)=stock_target_mount(row.target).context("unmapped UC1 envelope locator")?;
        let m=joint_frame(joint).context("unavailable UC1 envelope joint")?;
        ensure!(m.is_finite() && m.row(3)==glam::Vec4::W,"nonaffine UC1 envelope joint");
        let arms=[m.x_axis.truncate().as_dvec3().abs(),m.y_axis.truncate().as_dvec3().abs(),m.z_axis.truncate().as_dvec3().abs()];
        let column=arms.iter().map(|&v| v.element_sum()).fold(0_f64,f64::max);
        let row_sum=(arms[0]+arms[1]+arms[2]).max_element();
        // Spectral norm <= sqrt(matrix one norm * infinity norm).
        // A rigid locator has norm 1 even if the source matrix shrinks.
        let norm=(column*row_sum).sqrt().max(1.);
        let geometric_extent=f64::from(mount.w_axis.truncate().length())
            +row.offset.as_dvec3().length()+f64::from(row.axis_length)*0.5+f64::from(row.radius);
        let relative=m.w_axis.truncate().as_dvec3()-start;
        let along=if length2>0. {(relative.dot(delta)/length2).clamp(0.,1.)} else {0.};
        let extent=(geometric_extent*norm+f64::from(incoming_radius))*margin;
        if (relative-delta*along).length_squared()<=extent*extent {return Ok(false);}
    }
    Ok(true)
}

/// Test only for a separating axis, never a fabricated capsule hit.
fn swept_ball_separates_capsule(
    start:Vec3,delta:Vec3,incoming_radius:f32,capsule:Capsule,locator:Mat4,
)->Option<bool> {
    use glam::DVec3;
    let local=Mat4::from_rotation_translation(capsule.rotation,capsule.offset);
    let world=locator*local;
    let (rigid,scale)=decompose_transform(world).ok()?;
    // An animated scale/possible shear outside the audited initial
    // root scene is not a narrow proof. Cover the exact transformed
    // and merely rigid target by a single union along each tested axis.
    if !scale.abs_diff_eq(Vec3::ONE,1e-4) {return None;}
    let start=start.as_dvec3();
    let end=start+delta.as_dvec3();
    let center=world.w_axis.truncate().as_dvec3();
    let half=0.5*f64::from(capsule.axis_length);
    let affine=world.y_axis.truncate().as_dvec3()*half;
    let rotation=(rigid.rotation*Vec3::Y).as_dvec3()*half;
    let affine_pair=[center-affine,center+affine];
    let rigid_pair=[center-rotation,center+rotation];
    let candidate_radius=f64::from(incoming_radius);
    let raw_radius=f64::from(capsule.radius);
    let projection=|p:DVec3,a:DVec3,b:DVec3|{
        let ab=b-a;
        let d=ab.length_squared();
        if d>1e-18 {a+ab*((p-a).dot(ab)/d).clamp(0.,1.)}else{a}
    };
    let axis_is_separating=|axis:DVec3|{
        let Some(unit)=axis.try_normalize() else{return false;};
        // Project the full transformed ball, not a single axis of its
        // enclosing sphere. The margin only reduces negative receipts.
        let stretch=DVec3::new(
            unit.dot(world.x_axis.truncate().as_dvec3()),unit.dot(world.y_axis.truncate().as_dvec3()),
            unit.dot(world.z_axis.truncate().as_dvec3())).length().max(1.);
        let endpoints=[affine_pair,rigid_pair];
        let mut minimum=f64::INFINITY;
        let mut maximum=f64::NEG_INFINITY;
        for p in endpoints.into_iter().flatten() {
            let x=(p-start).dot(unit);
            minimum=minimum.min(x);
            maximum=maximum.max(x);
        }
        let sweep=(end-start).dot(unit);
        let pad=(candidate_radius+raw_radius*stretch)*(1.+64.*f64::from(f32::EPSILON));
        // Anchor all projective arithmetic at the tested center.
        minimum>sweep.max(0.)+pad || maximum<sweep.min(0.)-pad
    };
    let separated=[DVec3::X,DVec3::Y,DVec3::Z].into_iter().any(axis_is_separating)
        || [affine_pair,rigid_pair].into_iter().any(|[a,b]|{
            axis_is_separating((end-start).cross(b-a)) || [start,end].into_iter()
                .any(|p|axis_is_separating(p-projection(p,a,b)))
                || [a,b].into_iter().any(|p|axis_is_separating(p-projection(p,start,end)))
        });
    Some(separated)
}

/// ProcessNpc's original live target update normalizes the pose's
/// three basis columns through 46A20 before 6AD3C0 extracts a rigid
/// quaternion, preserving the translation. 56430–565B0 then composes
/// the local mount and capsule, not a scaled rendered joint shape.
pub(crate) fn rigid_process_npc_joint(frame: Mat4) -> Option<Mat4> {
    // Covers the validated positive, orthogonal case only. Unresolved
    // shear/reflection/zero still cannot create a synthetic miss.
    let (pose, _) = decompose_transform(frame).ok()?;
    Some(Mat4::from_rotation_translation(pose.rotation, pose.translation))
}

/// Bounded negative receipt for the early Dive Elena registered
/// ProcessNpc. Normalize before the capsule's authored local transform
/// in both cases. For the three virtual mount rows retain the union of
/// the rigid physical-bone-relative mount and a rigid projection of its
/// composed virtual transform; do not grant a miss on their order gap.
pub(crate) fn clears_rigid_process_npc_swept_sphere(
    rows: &[Capsule], start: Vec3, delta: Vec3, radius: f32,
    mut joint_frame: impl FnMut(&str) -> Option<Mat4>,
) -> Result<bool> {
    for &capsule in rows {
        let (name,mount)=stock_target_mount(capsule.target).context("unmapped live ProcessNpc target")?;
        let joint=joint_frame(name).context("unavailable live ProcessNpc joint")?;
        let Some(rigid)=rigid_process_npc_joint(joint) else { return Ok(false); };
        if swept_ball_separates_capsule(start,delta,radius,capsule,rigid*mount)!=Some(true) {
            return Ok(false);
        }
        if mount!=Mat4::IDENTITY
            && rigid_process_npc_joint(joint*mount).and_then(|candidate|
                swept_ball_separates_capsule(start,delta,radius,capsule,candidate))!=Some(true)
        { return Ok(false); }
    }
    Ok(true)
}

/// Same-frame native 914 exclusion for the existing exact target locators.
/// Other calls keep their established encompassing-sphere proof. If
/// neither broad nor narrower conservative geometry proves separation,
/// this cannot classify a hit, submit a response or advance a script.
#[allow(dead_code)]
pub(crate) fn clears_posed_capsules_for_world_914(rows:&[Capsule],start:Vec3,delta:Vec3,
    radius:f32,mut joint_frame:impl FnMut(&str)->Option<Mat4>)->Result<bool>
{
    if clears_posed_capsule_envelopes_for_sphere(rows,start,delta,radius,&mut joint_frame)? {return Ok(true);}
    for &capsule in rows {
        let (joint,offset)=stock_target_mount(capsule.target).context("unmapped UC1 world-motion locator")?;
        let frame=joint_frame(joint).context("unavailable posed UC1 world-motion locator")?*offset;
        if swept_ball_separates_capsule(start,delta,radius,capsule,frame)!=Some(true) {return Ok(false);}
    }
    Ok(true)
}

/// Geometric observation only. This does not infer a native query's
/// shape flags, selected quantized normal, signed overlap or time.
#[cfg(test)]
pub(crate) fn mounted_world_914_capsule_gap(
    rows: &[Capsule], start: Vec3, delta: Vec3, incoming_radius: f32,
    mut joint_frame: impl FnMut(&str) -> Option<Mat4>,
) -> Result<Vec<(u32, u32, f64, f64, f64, [f32; 3])>> {
    let start = start.as_dvec3();
    let end = start + delta.as_dvec3();
    rows.iter().map(|&row| {
        let (name, mount) = stock_target_mount(row.target).context("original target mount")?;
        let joint = joint_frame(name).context("original target joint")?;
        let (_, scale) = decompose_transform(joint)?;
        let local = Mat4::from_rotation_translation(row.rotation, row.offset);
        let rigid = rigid_process_npc_joint(joint).context("unresolved original rigid joint")?;
        let virtual_rigid = rigid_process_npc_joint(joint*mount).context("unresolved virtual rigid joint")?;
        let displaced = joint * mount * local;
        let moved_center = displaced.w_axis.truncate().as_dvec3();
        let half = f64::from(row.axis_length) * 0.5;
        let affine = displaced.y_axis.truncate().as_dvec3() * half;
        let (body, incoming) = (f64::from(row.radius), f64::from(incoming_radius));
        let gap = |to,frame: Mat4| {
            let world=frame*local;
            let center=world.w_axis.truncate().as_dvec3();
            let axis=world.y_axis.truncate().as_dvec3()*half;
            segment_gap_squared(start,to,center-axis,center+axis).sqrt() - body - incoming
        };
        let both = |to| gap(to,rigid*mount).min(gap(to,virtual_rigid));
        let rigid_gap = both(end);
        let rigid_initial = both(start);
        // The unnormalized old affine shape is only a comparison, with
        // a conservative maximum-stretch radius (negative is not a hit).
        let affine_gap_bound = segment_gap_squared(start,end,moved_center-affine,moved_center+affine)
            .sqrt() - body*f64::from(scale.max_element()) - incoming;
        Ok((row.target, row.group, rigid_gap, rigid_initial, affine_gap_bound, scale.to_array()))
    }).collect()
}

#[cfg(test)]
fn segment_gap_squared(a: glam::DVec3, b: glam::DVec3, c: glam::DVec3, d: glam::DVec3) -> f64 {
    let point_segment = |p: glam::DVec3, x: glam::DVec3, y: glam::DVec3| {
        let v = y-x;
        let denom = v.length_squared();
        let t = if denom > 0. { ((p-x).dot(v)/denom).clamp(0.,1.) } else { 0. };
        (p-(x+t*v)).length_squared()
    };
    let mut near = point_segment(a,c,d).min(point_segment(b,c,d))
        .min(point_segment(c,a,b)).min(point_segment(d,a,b));
    let (u,v,w) = (b-a,d-c,a-c);
    let cross = u.cross(v);
    let denom = cross.length_squared();
    if denom > 0. {
        let s = v.cross(w).dot(cross)/denom;
        let t = u.cross(w).dot(cross)/denom;
        if (0. ..=1.).contains(&s) && (0. ..=1.).contains(&t) {
            near = near.min((w+s*u-t*v).length_squared());
        }
    }
    near
}

#[cfg(test)]
#[test]
fn native_914_elena_locator_normalizes_before_authored_offset() {
    let rotation = Quat::from_rotation_y(0.7);
    let center = Vec3::new(1., 2., 3.);
    let source = Mat4::from_scale_rotation_translation(Vec3::new(1.04, 0.91, 0.8), rotation, center);
    let local = Mat4::from_rotation_translation(Quat::from_rotation_z(0.3), Vec3::X * 0.2);
    let geometry = rigid_process_npc_joint(source).unwrap() * local;
    assert!(geometry.w_axis.truncate().abs_diff_eq(center + rotation*(Vec3::X*0.2), 1e-6));
    assert!(!source.transform_point3(Vec3::X*0.2).abs_diff_eq(geometry.w_axis.truncate(), 1e-4));
    assert!(geometry.y_axis.truncate().is_normalized());
    let mut sheared = source;
    sheared.y_axis += source.x_axis * 0.2;
    assert!(rigid_process_npc_joint(sheared).is_none());
    assert!(rigid_process_npc_joint(Mat4::from_scale(Vec3::new(-1.,1.,1.))).is_none());
}

#[test]
#[ignore = "requires original clear UC1 executable"]
fn uc1_retail_process_npc_world_target_strips_pose_scale_before_mount() -> Result<()> {
    let root=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let executable=std::fs::read(root.ancestors().nth(2).context("original USRDIR")?.join("EBOOT.elf"))?;
    for (at,w) in [
        (0xB2044,0x4bfa_3f15),(0x56430,0x4bff_05f1),
        (0x46B84,0x1042_486e),(0x46B8C,0x1063_482e),(0x46B98,0x1084_4b2e),
        (0x46BC8,0x4866_67f9),(0x6AD4B8,0x913d_0010),(0x6AD4BC,0x7c00_30ce),
        (0x56514,0x116b_69ae),(0x56578,0x13ea_4a2e),(0x565B0,0x13c6_380a),
        (0x5613C,0x9009_0094),(0x56154,0x9349_008c),(0x56A6C,0x4862_e975),
        (0x3B2770,0x3800_0080),(0x3B2848,0x9001_0078),
        (0x56BC4,0x912b_00cc),(0x56BC8,0x912b_00d0),
    ] {
        let off=at-0x10000;
        let bytes=executable.get(off..off+4).context("original target locator slice")?;
        assert_eq!(u32::from_be_bytes(bytes.try_into()?),w,"original ProcessNpc capsule pose {at:x}");
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn native_914_mounted_diagnostic_measures_segments_not_only_endpoints() {
    use glam::DVec3 as V;
    let gap = |c,d| segment_gap_squared(-V::X,V::X,c,d);
    assert_eq!(gap(V::Y+V::Z,V::Y-V::Z),1.);
    assert_eq!(gap(V::Y,-V::Y),0.);
    assert_eq!(gap(V::X+V::Y,2.*V::X+V::Y),1.);
    assert_eq!(gap(3.*V::X,3.*V::X),4.);
}

#[cfg(test)]
#[test]
fn native_914_axis_separation_keeps_tangency_and_real_overlap_unresolved() {
    let capsule=Capsule{target:0,group:1,offset:Vec3::ZERO,rotation:Quat::IDENTITY,
        radius:0.25,axis_length:5.};
    let delta=Vec3::new(0.,0.,1.);
    let test=|x|swept_ball_separates_capsule(Vec3::new(x,0.,-0.5),delta,0.5,capsule,Mat4::IDENTITY);
    assert_eq!(test(1.),Some(true));
    assert_eq!(test(0.75),Some(false));
    assert_eq!(test(0.5),Some(false));
    assert_eq!(swept_ball_separates_capsule(Vec3::X,delta,0.5,capsule,
        Mat4::from_scale(Vec3::new(1.1,1.,1.))),None);
}

/// Conservative possible-contact test for 316920's original 1 m sphere
/// against original posed ProcessNpc capsules. Initial overlap counts as
/// possible, even though the ordinary outside-ray API deliberately drops it.
pub(crate) fn overlaps_aim_correction(rows: &[Capsule], start: Vec3, delta: Vec3,
    mut joint_frame: impl FnMut(&str) -> Option<Mat4>) -> Result<bool>
{
    let limit=delta.length();
    ensure!(start.is_finite() && limit.is_finite() && limit>0., "invalid UC1 correction segment");
    let direction=delta/limit;
    for shape in rows.iter().copied() {
        let (joint, offset) = stock_target_mount(shape.target).context("unmapped UC1 target locator")?;
        let frame = joint_frame(joint).context("unavailable UC1 posed joint")? * offset;
        let query=shape.query(frame, crate::uc1_aimed_fire::PlayerAimCorrectionProbe::RADIUS)?;
        if query.closest_point(start).distance_squared(start) <= 1e-10
            || query.ray_from_outside(start,direction,limit,false).is_some() { return Ok(true); }
    }
    Ok(false)
}

/// Bound the full published ordinary-layer clip interval, not one bind
/// pose. Linear/step translation norms and scale components are maximized
/// at keys. Rotation is norm-preserving; entry/rest must be included.
pub(crate) fn ordinary_pose_capsule_radius(model: &crysirror_asset::pbr::PbrModel,
    strips: &[crate::uc1_anim::PoseLayer], rows: &[Capsule]) -> Option<f32>
{
    use crysirror_asset::pbr::{ChannelPath,Interpolation};
    let n=model.nodes.len();
    if n==0 || rows.is_empty() || strips.is_empty()
        || strips[0].additive || strips[1..].iter().any(|s|!s.additive) { return None; }
    let mut parent=vec![None;n];
    for (i,node) in model.nodes.iter().enumerate() {
        for &child in &node.children {
            if parent.get_mut(child)?.replace(i).is_some() { return None; }
        }
    }
    let rest:Vec<_>=model.nodes.iter().map(|node| [
        node.rest.translation.as_dvec3().length(), node.rest.scale.as_dvec3().abs().max_element()
    ]).collect();
    if rest.iter().flatten().any(|v|!v.is_finite()) { return None; }
    let mut bounds=rest.clone();
    for strip in strips {
        if !(0. ..=1.).contains(&strip.blend) { return None; }
        let mut clips=model.animations.iter().filter(|c|c.name==strip.clip);
        let clip=clips.next()?;
        if clips.next().is_some() { return None; }
        let mut current=rest.clone();
        let mut keyed=vec![false;n];
        for c in &clip.channels {
            if c.times.is_empty() || c.times.len()!=c.values.len()
                || !matches!(c.interpolation,Interpolation::Step|Interpolation::Linear)
                || c.values.iter().flatten().any(|v|!v.is_finite())
            { return None; }
            *keyed.get_mut(c.node)?=true;
            let value=c.values.iter().map(|v|glam::DVec3::new(f64::from(v[0]),f64::from(v[1]),f64::from(v[2])));
            let row=current.get_mut(c.node)?;
            match c.path {
                ChannelPath::Translation=>row[0]=value.map(|v|v.length()).fold(row[0],f64::max),
                ChannelPath::Scale=>row[1]=value.map(|v|v.abs().max_element()).fold(row[1],f64::max),
                ChannelPath::Rotation=>{},
            }
        }
        for (i,[translation,scale]) in current.into_iter().enumerate().filter(|(i,_)|keyed[*i]) {
            let row=&mut bounds[i];
            if strip.additive {
                let w=f64::from(strip.blend);
                row[0]+=w*translation;
                row[1]*=(1.-w+w*scale).max(1.);
            } else {
                row[0]=row[0].max(translation);
                row[1]=row[1].max(scale);
            }
        }
    }
    let mut maximum=0f64;
    for shape in rows {
        let (name,mount)=stock_target_mount(shape.target)?;
        let mut matches=model.nodes.iter().enumerate().filter(|(_,node)|node.name==name);
        let (mut node,_)=matches.next()?;
        if matches.next().is_some() { return None; }
        let mut r=(mount.transform_point3(shape.offset)).as_dvec3().length()
            + 0.5*f64::from(shape.axis_length)+f64::from(shape.radius);
        for depth in 0..=n {
            if depth==n { return None; }
            let [translation,scale]=bounds[node];
            r=translation+r*scale.max(1.);
            if let Some(index)=parent[node] { node=index; } else { break; }
        }
        maximum=maximum.max(r);
    }
    // Only a roundoff guard, not an inferred body radius.
    let answer=(maximum*(1.+64.*f64::from(f32::EPSILON))) as f32;
    (answer.is_finite() && answer>0.).then_some(answer)
}

/// Direct virtual locator registrations in ProcessNpc::SetupTarget.
/// Head and neck use 478d0 with its explicit Y offset. The spine's
/// VMX sin/cos lanes evaluate a local X quaternion from the constant
/// half-angle 0x3f6a927f. Limb locators are direct 468f0 registrations.
pub(crate) fn stock_target_mount(target: u32) -> Option<(&'static str, Mat4)> {
    let translated = Mat4::from_translation(Vec3::Y * f32::from_bits(0x3d8f_5c29));
    let torso = || Mat4::from_rotation_x(2. * f32::from_bits(0x3f6a_927f));
    Some(match target {
        0x9c4f_b3b0 => ("headb", translated),                  // 3b1a20..3b1adc
        0xc41d_f4de => ("heada", translated),                  // 3b1af8..3b1ba4
        0x8e1d_5eef => ("spineb", torso()),                    // 3b1c00..3b1dd4
        0x8797_56d8 => ("l_shoulder", Mat4::IDENTITY),         // 3b1e24
        0x3411_880a => ("r_shoulder", Mat4::IDENTITY),         // 3b1e60
        0xf23d_57ff => ("l_elbow", Mat4::IDENTITY),            // 3b1e9c
        0xc7cc_d918 => ("r_elbow", Mat4::IDENTITY),            // 3b1ed8
        0xc2c7_15dc => ("l_upper_leg", Mat4::IDENTITY),        // 3b1fd0..3b1fe8
        0x7141_cb0e => ("r_upper_leg", Mat4::IDENTITY),        // 3b1f94..3b1fac
        0xce0d_66d3 => ("l_knee", Mat4::IDENTITY),             // 3b200c..3b2024
        0xbed8_2340 => ("r_knee", Mat4::IDENTITY),             // 3b2048..3b2060
        0x56b6_8bd7 => ("l_ankle", Mat4::IDENTITY),            // 3b207c..3b209c
        0x6347_0530 => ("r_ankle", Mat4::IDENTITY),            // 3b20b8..3b20d8
        _ => return None,
    })
}

#[derive(Default)]
pub(crate) struct Catalog(HashMap<u32, Vec<Capsule>>);

impl Catalog {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(sid(MODULE), bytes)?.clone();
        ensure!(dc.uc1, "expected the UC1 native capsule-settings module");
        let inside = |at: u32, len: u32| -> Result<()> {
            ensure!(at.checked_sub(module.base).and_then(|x|x.checked_add(len)).is_some_and(|x|x<=module.len),
                "UC1 capsule pointer outside its module");
            Ok(())
        };
        let mut table = HashMap::new();
        for (id, row) in module.entries {
            if dc.mem.type_of(row)? != EXPORT_KIND { continue; }
            let mark = row.checked_sub(4).context("UC1 capsule class")?;
            inside(mark, 12)?;
            ensure!(dc.mem.u32(mark)? == CLASS, "unexpected UC1 capsule table class");
            let (n, start) = (dc.mem.u32(row)?, dc.mem.u32(row+4)?);
            ensure!((1..=64).contains(&n), "invalid UC1 capsule count");
            inside(start, n*0x40)?;
            let mut list = Vec::with_capacity(n as usize);
            for p in (0..n).map(|i|start+0x40*i) {
                let target = dc.mem.u32(p+0x30)?;
                let label = dc.mem.u32(p+0x2c)?;
                inside(label,1)?;
                let label = dc.mem.cstr(label)?;
                ensure!(!label.is_empty() && label.len()<128 && sid(&label)==target,
                    "UC1 capsule has a mismatched virtual locator");
                let capsule = Capsule { target, group:dc.mem.u32(p+0x28)?,
                    offset:Vec3::new(dc.mem.f32(p)?,dc.mem.f32(p+4)?,dc.mem.f32(p+8)?),
                    rotation:Quat::from_xyzw(dc.mem.f32(p+0x10)?,dc.mem.f32(p+0x14)?,
                        dc.mem.f32(p+0x18)?,dc.mem.f32(p+0x1c)?),
                    radius:dc.mem.f32(p+0x20)?, axis_length:dc.mem.f32(p+0x24)? };
                ensure!(capsule.offset.is_finite() && capsule.rotation.is_finite()
                    && (capsule.rotation.length_squared()-1.).abs()<1e-4
                    && dc.mem.f32(p+0xc)?==1. && capsule.radius.is_finite() && capsule.radius>0.
                    && capsule.axis_length.is_finite() && capsule.axis_length>=0.,
                    "invalid UC1 capsule dimensions/local frame");
                list.push(capsule);
            }
            ensure!(table.insert(id,list).is_none(), "duplicate native UC1 capsule settings");
        }
        ensure!(table.contains_key(&sid("*npc-capsule-settings*")), "UC1 default capsule settings missing");
        Ok(Self(table))
    }

    pub(crate) fn len(&self) -> usize { self.0.len() }

    pub(crate) fn select(&self, art: &str) -> Option<(u32, &[Capsule])> {
        ensure_art_name(art)?;
        // ProcessNpc::SetupTarget 3b2684 formats this from its art group,
        // and 3b2964 falls back to the original NPC table (not UC2).
        let id = sid(&format!("*{art}-capsule-settings*"));
        let fallback = sid("*npc-capsule-settings*");
        self.0.get(&id).map(|rows|(id, rows.as_slice()))
            .or_else(|| self.0.get(&fallback).map(|rows|(fallback,rows.as_slice())))
    }
}

fn ensure_art_name(art: &str) -> Option<()> {
    (!art.is_empty() && art.len() + "*-capsule-settings*".len() <= 127 && art.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b,b'-'|b'_'))).then_some(())
}

#[test]
fn uc1_posed_target_query_preserves_shape_order_occlusion_and_mount() -> Result<()> {
    let target = sid("targHead");
    let capsule = Capsule { target, group: 3, offset: Vec3::ZERO,
        rotation: Quat::IDENTITY, radius: 0.25, axis_length: 1.5 };
    let shifted = Capsule { offset: Vec3::X, group: 7, ..capsule };
    let root = Mat4::from_rotation_translation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Vec3::new(0., 0., 5.));
    let frame = |joint: &str| (joint == "headb").then_some(root);
    let origin = Vec3::new(0., 0., 0.);
    let rows = [shifted, capsule, capsule];
    assert!(cast_posed(&rows, origin, Vec3::Z, 4.7, frame)?.is_none());
    assert!(!overlaps_aim_correction(&[capsule],origin,Vec3::Z*3.7,frame)?);
    assert!(overlaps_aim_correction(&[capsule],origin,Vec3::Z*3.8,frame)?);
    assert!(overlaps_aim_correction(&[capsule],Vec3::new(0.,0.,5.),Vec3::Z,frame)?);
    let hit = cast_posed(&rows, origin, Vec3::Z, 5., frame)?.context("posed actor surface")?;
    assert_eq!((hit.row, hit.target, hit.group), (1, target, 3));
    assert!((hit.surface.distance - 4.75).abs() < 0.0001);
    assert!(hit.surface.normal.abs_diff_eq(-Vec3::Z, 0.0001));
    assert!(cast_posed(&rows, origin, Vec3::Z, 5., |_| None).is_err());
    assert!(cast_posed(&rows, origin, Vec3::splat(f32::MAX), 5., frame).is_err());
    assert!(cast_posed(&rows, origin, Vec3::Z, 5., |_| Some(Mat4::from_scale(Vec3::splat(2.)))).is_err());
    Ok(())
}

#[test]
#[ignore = "uses the installed original UC1 target capsule settings"]
fn uc1_retail_capsules_keep_stock_joint_keys_lengths_and_the_fallback() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let catalog = Catalog::read(&std::fs::read(root.join("dc1/characters-collision-settings.bin"))?)?;
    assert_eq!(catalog.len(),42);
    let (fallback, ordinary)=catalog.select("not-a-stock-npc").context("stock NPC fallback")?;
    assert_eq!(fallback,0xc51d_8e9e);
    assert!(catalog.select("not a name").is_none());
    let mut check = 0;
    for art in ["pir-smg-2a", "pir-smg-2b", "pir-smg-3a", "pir-smg-4a",
        "pir-smg-6a", "pir-smg-7a", "pir-smg-9a", "pir-smg-10a"] {
        let (id, rows)=catalog.select(art).with_context(||format!("stock NPC {art}"))?;
        assert_ne!(id,fallback,"must select the actual costume table");
        assert_eq!(rows.len(),15);
        assert_eq!(rows[0].target,sid("targHead"));
        assert_eq!(rows[1].target,rows[0].target,"retain both original capsules for one target");
        assert_eq!((rows[0].group,rows[2].group),(1,0));
        assert_eq!((rows[3].radius,ordinary[3].radius),(0.16,0.14));
        let move_to=Mat4::from_rotation_translation(Quat::from_rotation_z(0.3),Vec3::new(2.,3.,4.));
        let (p,q)=rows[9].endpoints(move_to).context("original NPC capsule endpoints")?;
        assert!(((p+q)*0.5).abs_diff_eq(move_to.transform_point3(rows[9].offset),1e-5));
        assert!((p.distance(q)-rows[9].axis_length).abs()<1e-5);
        check+=1;
    }
    assert_eq!(check,8);
    Ok(())
}

#[cfg(feature="runtime")]
#[test]
#[ignore="requires mounted original UC1 Dive Boat actor packages"]
fn uc1_retail_opening_actors_keep_distinct_pak_collision_ownership() -> Result<()> {
    use crate::collision::{uc1_empty_foreground_descriptor,uc1_foreground_pieces};
    use crysirror_core::vfs::VfsProvider;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let art=crate::adapter::tests::installed_archive_at(&disc,"uc1-dive-steering-owners","actor20.psarc")?;
    let read=|name:&str|crate::mesh::Loaded::read(art.open(name)?.as_ref(),256<<20);
    // Real relocated ARTGROUP +0x30, not a test for the absence of
    // COLLISION_DATA_FOREGROUND in the directory. The NPC's target
    // settings are selected separately from those physical pieces.
    for name in ["hero-divesuit","elena-divesuit","diveboat-particle-rig","seaplane-lod0",
        "pir-smg-10a","pir-smg-2a","pir-smg-2b","pir-smg-3a","pir-smg-4a","pir-smg-9a"]
    {
        assert!(uc1_empty_foreground_descriptor(&read(&format!("{name}.pak"))?),
            "mounted explicit empty foreground owner {name}");
    }
    for (name,count) in [("diveboat-cratestack.pak",1),("pirate-boat.pak",41),
        ("crane.pak",16),("groundplate.pak",1),("groundplate-round.pak",1)]
    {
        let loaded=read(name)?;
        assert!(!uc1_empty_foreground_descriptor(&loaded));
        assert_eq!(uc1_foreground_pieces(&loaded)?.len(),count,"original rigid owner {name}");
    }
    Ok(())
}
