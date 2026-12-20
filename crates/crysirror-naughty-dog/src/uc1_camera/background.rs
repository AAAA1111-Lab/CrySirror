// SPDX-License-Identifier: MPL-2.0
//! Authored UC1 legacy background collision, not a render-mesh fallback.
//!
//! This reader covers the 8/11 auxiliary collision islands from
//! `0x2001` COLLISION_DATA_BACKGROUND. Keep primary type-5 (water in
//! this stage) and dynamic foreground shapes in their own registrations.
use anyhow::{Result, ensure};
use glam::{DVec3, Vec3};

use crate::mesh::Loaded;

const MAX_ISLANDS: usize = 4096;
const MAX_FACES: usize = 1_048_576;
const FACE_PACKET: usize = 160;
const LANES: usize = 8;
const FIXED_SCALE: f32 = 1. / 2048.;
// 10069B70 → 5F69A4 → 5F6A6C; candidate culling and the
// 5FDCB8/BC near comparisons both see this separate Type-E padding.
const TYPE_E_SPHERE_STAGE_PAD:f32=f32::from_bits(0x3c23_d70a);

/// Per-face mask/value from the query's +12/+14 halfwords.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct FaceFilter {
    mask: u16,
    expected: u16,
}

#[allow(dead_code)]
impl FaceFilter {
    pub(crate) const FLOOR: Self = Self {
        mask: 0,
        expected: 0,
    };
    pub(crate) const CAMERA: Self = Self {
        mask: 0x2000,
        expected: 0,
    };
    /// 316e60..78 -> 300d58..74 maps the original aim descriptor
    /// to separate per-face mask (0x0200) and expected value (0).
    pub(crate) const AIM_RAY: Self = Self {
        mask: 0x0200,
        expected: 0,
    };

    /// Actual sphere query 5f6618 packs the two PlayerCollision
    /// halfwords independently from the job's operation flags. This
    /// does not label inherited foreground/Water as type-E.
    pub(crate) fn for_ground_probe(probe:crate::uc1_player_graph::GroundCollisionProbe)->Self {
        let (mask,expected)=probe.surface_filter();
        Self {mask,expected}
    }

    fn admits(self, raw: u16) -> bool {
        // 6026a8..6026d4 broadcasts mask then expected. 603474
        // reads the packet's +144 word; 603554/603590 executes
        // vcmpequh(face_word & query_mask, query_expected).
        raw & self.mask == self.expected
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Face {
    pub(crate) vertices: [Vec3; 3],
    /// Packet+144 is separate from the shape+100 packed per-face table.
    /// Preserve both words without relabeling a sequel PAT bit.
    pub(crate) native_surface: u16,
    pub(crate) native_flags: u16,
}

/// One exact supported type-E flat-plane receipt. It is deliberately
/// narrower than the generic closest-point projection: no posed/group
/// transforms, non-flat face, rim, water or unregistered shape is a hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FlatSupportReceipt {
    pub(crate) fraction: f32,
    pub(crate) normal_q15: [i16; 3],
    pub(crate) packet_pat: u16,
}

impl FlatSupportReceipt {
    pub(crate) fn original_input(self)->crate::uc1_player_graph::GroundSupportHit {
        crate::uc1_player_graph::GroundSupportHit {
            native_pat:u32::from(self.packet_pat),
            // 3013E4..3013EC sign-extend the first lanes and divide by 2^15.
            normal_y:f32::from(self.normal_q15[1])/32768.,
        }
    }
}

/// Bounded native Style-E primary support subset: both adjacent
/// registered faces converge on their same finite, front-facing edge.
/// Numerical guards below are proof margins, not physics parameters.
fn shared_primary_edge(start:DVec3,delta:DVec3,radius:f64,
    faces:[[Vec3;3];2]) -> Option<(f64,DVec3)> {
    let [first,second]=faces.map(|vertices|vertices.map(|v|v.as_dvec3()));
    let mut matching=first.into_iter().filter(|v|second.contains(v));
    let (a,b)=(matching.next()?,matching.next()?);
    if matching.next().is_some() {return None;}
    let edge=b-a;
    let length_squared=edge.length_squared();
    if length_squared<=1e-8 {return None;}
    let without_axis=|v:DVec3|v-edge*(v.dot(edge)/length_squared);
    let (q,m)=(without_axis(start-a),without_axis(delta));
    let (aa,bb,cc)=(m.length_squared(),q.dot(m),q.length_squared()-radius*radius);
    let discr=bb*bb-aa*cc;
    if aa<=1e-8 || bb>=0. || cc<=0. || discr<=0. {return None;}
    let fraction=cc/(-bb+discr.sqrt());
    if !(0. ..1.).contains(&fraction) {return None;}
    let impact=start+delta*fraction;
    let along=(impact-a).dot(edge)/length_squared;
    if !(0.02 ..0.98).contains(&along) {return None;}
    let plane_axis=q+m*fraction;
    let normal=plane_axis/radius;
    if normal.y<=0.405 || normal.dot(delta)>=-0.01 {return None;}
    for face in [first,second] {
        let c=face.into_iter().find(|v|*v!=a && *v!=b)?;
        let front=(face[1]-face[0]).cross(face[2]-face[0]).try_normalize()?;
        let toward_third=without_axis(c-a).try_normalize()?;
        // The original one-sided faces see the sphere, and neither
        // plane/vertex can preempt their strictly outward edge feature.
        if normal.dot(front)<=0.002 || normal.dot(toward_third)>=-0.002 {return None;}
    }
    Some((fraction,normal))
}

fn sphere_prefix_strictly_separated(from:DVec3,to:DVec3,radius:f64,tri:[Vec3;3])->bool {
    let [a,b,c]=tri.map(|v|v.as_dvec3());
    let area=(b-a).cross(c-a);
    let Some(front)=area.try_normalize() else {return false;};
    let planar=to-front*(to-a).dot(front);
    let sides=[(a,b),(b,c),(c,a)];
    let nearest=if sides.iter().all(|&(p,q)|(q-p).cross(planar-p).dot(front)>=0.) {
        planar
    } else {
        let at=|p:DVec3,q:DVec3|{
            let axis=q-p;
            p+axis*((to-p).dot(axis)/axis.length_squared()).clamp(0.,1.)
        };
        sides.into_iter().map(|(p,q)|at(p,q))
            .min_by(|p,q| p.distance_squared(to).total_cmp(&q.distance_squared(to))).unwrap()
    };
    let Some(axis)=(to-nearest).try_normalize() else {return false;};
    tri.into_iter().all(|v|{
        let v=v.as_dvec3();
        (from-v).dot(axis).min((to-v).dot(axis))>radius
    })
}

/// Nearest feature at the cropped endpoint of the scoped 786 Type-E
/// worker. Keep facing from the original winding separate from the
/// normal from that feature to the sphere.
#[cfg(test)]
fn drop_nearest_at_start(from:DVec3,tri:[Vec3;3])->Option<(DVec3,DVec3,bool)> {
    let [a,b,c]=tri.map(|v|v.as_dvec3());
    let front=(b-a).cross(c-a).try_normalize()?;
    let foot=from-front*(from-a).dot(front);
    let sides=[(a,b),(b,c),(c,a)];
    if sides.iter().all(|&(p,q)|(q-p).cross(foot-p).dot(front)>0.00001) {
        return Some((foot,front,true));
    }
    // Boundary points go through the finite edges, including vertices.
    let points=sides.map(|(p,q)|{
        let edge=q-p;
        p+edge*((from-p).dot(edge)/edge.length_squared()).clamp(0.,1.)
    });
    let closest=points.into_iter().min_by(|a,b|a.distance_squared(from).total_cmp(&b.distance_squared(from)))?;
    closest.is_finite().then_some((closest,front,false))
}

#[cfg(test)]
fn a0_drop_face_bounds_overlap(start:Vec3,delta:Vec3,vertices:[Vec3;3])->bool {
    let [a,b,c]=vertices;
    let pad=Vec3::splat(0.52);
    a.min(b).min(c).cmple(start.max(start+delta)+pad).all()
        && a.max(b).max(c).cmpge(start.min(start+delta)-pad).all()
}
impl Background {
    /// Local source receipt only. Decode and revalidate interior face
    /// winners on both initial overlapping spheres, not stored contact
    /// records. The caller must close the other live source registrations.
    #[cfg(test)]
    pub(crate) fn a0_drop_first_zero_rows(&self,root:Vec3)
        ->Result<Option<[crate::uc1_player_graph::GroundDualContactRow;2]>> {
        use crate::uc1_player_graph::{GroundCollisionMove,GroundDualContactRow};
        if !self.turn_wrappers_covered || !root.is_finite()
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
        {return Ok(None);}
        let Some(island)=self.islands.get(4).filter(|i|i.groups.len()==69)else{return Ok(None);};
        let lower=root+Vec3::Y*0.5;
        let mut rows=Vec::with_capacity(2);
        for (slot,start,(group,index)) in [(0,lower,(43,11)),(1,lower+Vec3::Y*0.75,(46,12))] {
            let whole_drop=Vec3::NEG_Y*0.5;
            if self.primary_overlap(start,whole_drop,0.52) {return Ok(None);}
            let center=start.as_dvec3();
            let choices=if slot==0 {[(group,index),(43,10)]}else{[(group,index),(group,index)]};
            let Some(((group,index),face,(point,front,interior)))=choices.into_iter().find_map(|(g,k)|{
                let face=island.groups.get(g)?.faces.get(k).filter(|f|(f.native_surface,f.native_flags)==(3,0))?;
                let contact=drop_nearest_at_start(center,face.vertices)?;
                (slot==1 || contact.2).then_some(((g,k),face,contact))
            })else{return Ok(None);};
            let offset=center-point;
            let distance=offset.length();
            let Some(normal)=offset.try_normalize()else{return Ok(None);};
            if !(0.1..0.499).contains(&distance) || normal.y<0.1 || normal.dot(front)<=0.01
            {return Ok(None);}
            // The same upper surface changes from finite interior to
            // its exact authored shared edge. Both sources then emit
            // the same point/normal/PAT; no earlier/later edge is
            // waived, and an endpoint or coincident other feature
            // cannot count as the shared stock edge.
            let paired=if interior {false}else{
                if slot!=1 {return Ok(None);}
                let Some(other)=island.groups.get(48).and_then(|g|g.faces.get(3))
                    .filter(|f|(f.native_surface,f.native_flags)==(3,0))
                else{return Ok(None);};
                let shared=face.vertices.into_iter().filter(|v|other.vertices.contains(v))
                    .map(|v|v.as_dvec3()).collect::<Vec<_>>();
                let [a,b]=shared.as_slice()else{return Ok(None);};
                let axis=*b-*a;
                let along=(point-*a).dot(axis)/axis.length_squared();
                if !(0.02..0.98).contains(&along)
                    || (*a+axis*along).distance(point)>0.000002
                {return Ok(None);}
                let Some((alt,alt_front,false))=drop_nearest_at_start(center,other.vertices)
                else{return Ok(None);};
                if alt.distance(point)>0.000002 || normal.dot(alt_front)<=0.01
                {return Ok(None);}
                true
            };
            // The native worker clips travel to zero on each original
            // initial overlap. Rank candidates at that endpoint; don't
            // let a later untrimmed collision preempt it.
            let limit=if slot==0 {0.50003}else{distance+0.00025};
            for (i,j,g) in self.candidate_groups(start,Vec3::ZERO,0.52)? {
                for (k,face) in g.faces.iter().enumerate() {
                    if i==4 && ((j,k)==(group,index) || paired && (j,k)==(48,3)) {continue;}
                    if !a0_drop_face_bounds_overlap(start,Vec3::ZERO,face.vertices)
                        || GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(face.native_surface).is_none()
                        || sphere_prefix_strictly_separated(center,center,limit,face.vertices)
                    {continue;}
                    // Lower only needs a confirmed zero from an
                    // opposing initial overlap, not the later PAT3
                    // sub-winner: all these same-wrapper contenders
                    // remain zero and do not replace the tied upper.
                    if slot==0 && i==4 && (43..=52).contains(&j)
                        && (face.native_surface,face.native_flags)==(3,0)
                    {continue;}
                    return Ok(None);
                }
            }
            let lanes=normal.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16);
            rows.push(GroundDualContactRow{slot,normal_q15:lanes,surface:3,
                point_offset:(point-center).as_vec3().to_array(),signed_score:(0.5-distance) as f32});
        }
        Ok(rows.try_into().ok())
    }

    /// A later installed A0 dual 786 invocation starts with a true
    /// zero lower overlap, while the whole upper shape starts
    /// outside the padded envelope. Prove the actual nearest opposed
    /// finite carrier, not an arbitrary frame-indexed normal. Exact
    /// or numerically ambiguous competing faces remain unresolved.
    #[cfg(test)]
    pub(crate) fn a0_drop_initial_lower_precedes_upper(&self,root:Vec3)
        ->Result<Option<crate::uc1_player_graph::GroundDualContactRow>>
    {
        let Some(rows)=self.a0_drop_initial_lower_possible_parents(root)?else{return Ok(None);};
        Ok(match rows.as_slice(){[(_,row)]=>Some(*row), _=>None})
    }

    /// All indistinguishable lower rows are returned only inside the
    /// original authored carrier set. They are alternatives, not a
    /// newly sorted 3019A0 winning packet.
    #[cfg(test)]
    pub(crate) fn a0_drop_initial_lower_possible_parents(&self,root:Vec3)
        ->Result<Option<Vec<((usize,usize,usize),crate::uc1_player_graph::GroundDualContactRow)>>>
    {
        use crate::uc1_player_graph::{GroundCollisionMove,GroundDualContactRow};
        if !self.turn_wrappers_covered || !root.is_finite()
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
        {return Ok(None);}
        let lower=root+Vec3::Y*0.5;
        let upper=lower+Vec3::Y*0.75;
        let drop=Vec3::NEG_Y*0.5;
        if self.primary_overlap(lower,drop,0.52) || self.primary_overlap(upper,drop,0.52) {
            return Ok(None);
        }
        let admits=|pat|GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(pat).is_some();
        for (_,_,group) in self.candidate_groups(upper,Vec3::ZERO,0.52)? {
            if group.faces.iter().filter(|face|admits(face.native_surface)).any(|face|
                !sphere_prefix_strictly_separated(upper.as_dvec3(),upper.as_dvec3(),0.512,face.vertices))
            {return Ok(None);}
        }
        let lower64=lower.as_dvec3();
        let mut nearest=f64::INFINITY;
        let mut opposing=Vec::new();
        for (i,j,group) in self.candidate_groups(lower,Vec3::ZERO,0.52)? {
            for (k,face) in group.faces.iter().enumerate() {
                if !admits(face.native_surface)
                    || sphere_prefix_strictly_separated(lower64,lower64,0.50105,face.vertices)
                {continue;}
                let Some((p,front,inside))=drop_nearest_at_start(lower64,face.vertices)
                else{return Ok(None);};
                let offset=lower64-p;
                let distance=offset.length();
                let Some(n)=offset.try_normalize()else{return Ok(None);};
                if n.y< -0.001 {continue;}
                // At the original 3197/3209 fork, 3197 is just inside
                // its authored finite plane (the previous strict
                // interior margin classifies it as its adjacent edge).
                // Keep both interpretations if, and only if, the other
                // geometry/owner checks can close every such request.
                let mut boundary_face=false;
                if (i,j,k)==(4,46,5) && !inside {
                    let [a,b,c]=face.vertices.map(|v|v.as_dvec3());
                    let signed=(lower64-a).dot(front);
                    let foot=lower64-front*signed;
                    let tiny=foot.distance(p);
                    if signed>0.
                        && (0.000002..0.000008).contains(&tiny)
                        && [(a,b),(b,c),(c,a)].into_iter().all(|(a,b)|
                            (b-a).cross(foot-a).dot(front)>0.0000001)
                    {
                        boundary_face=true;
                        opposing.push((signed,(i,j,k),true,1.,front,face));
                        nearest=nearest.min(signed);
                    }
                }
                opposing.push((distance,(i,j,k),inside||boundary_face,n.dot(front),n,face));
                if n.y>0.001 {nearest=nearest.min(distance);}
            }
        }
        if !nearest.is_finite(){return Ok(None);}
        let mut out=Vec::new();
        for (distance,who,inside,side,n,face) in opposing.into_iter().filter(|v|v.0-nearest<=0.00012) {
            let interior_distance=(0.025..0.499).contains(&distance)
                || who==(4,46,12) && (0.01..0.025).contains(&distance);
            if !inside || side<=0.9999 || !interior_distance
                || !(0.12..0.3).contains(&n.y) || who.0!=4 || !(43..=52).contains(&who.1)
                || (face.native_surface,face.native_flags)!=(3,0)
            {return Ok(None);}
            let q=n.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16);
            out.push((who,GroundDualContactRow{slot:0,normal_q15:q,surface:3,
                point_offset:(-n*distance).as_vec3().to_array(),signed_score:(0.5-distance) as f32}));
        }
        match out.as_slice() {
            [_]=>Ok(Some(out)),
            [(a,_),(b,_)] if (*a,*b)==((4,46,5),(4,47,1))=>Ok(Some(out)),
            [(a,_),(b,_),(c,_)] if (*a,*b,*c)==((4,46,5),(4,46,5),(4,47,1))=>Ok(Some(out)),
            _=>Ok(None),
        }
    }

    /// Zero-cut proof only; the upper initial shape may still hit
    /// later. At the terminal AP the lower clips to zero first.
    #[cfg(test)]
    pub(crate) fn a0_pool16_terminal_upper_initial_clear(&self,start:Vec3)->Result<bool>{
        use crate::uc1_player_graph::GroundCollisionMove;
        if !self.turn_wrappers_covered || self.primary_overlap(start,Vec3::ZERO,0.52) {
            return Ok(false);
        }
        for (_,_,g) in self.candidate_groups(start,Vec3::ZERO,0.52)? {
            if g.faces.iter().any(|face|
                GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(face.native_surface).is_some()
                    && !sphere_prefix_strictly_separated(start.as_dvec3(),start.as_dvec3(),0.512,face.vertices))
            {return Ok(false);}
        }
        Ok(true)
    }

    /// The outgoing Pool16 AP is not on the established lip. At this
    /// cold source the downward sweep starts behind these same faces,
    /// and only original front/edge clipping could stop it. Verify
    /// separation for each finite edge and no scored endpoint row.
    #[cfg(test)]
    pub(crate) fn a0_pool16_terminal_cold_miss(&self,
        query:crate::uc1_player_graph::GroundCollisionSupportQuery)->Result<bool>
    {
        if !self.turn_wrappers_covered || query.probe.radius!=0.05 || query.delta!=[0.,-0.7,0.] {
            return Ok(false);
        }
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let (from,end)=(start.as_dvec3(),(start+delta).as_dvec3());
        let pad=0.05105;
        if self.primary_overlap(start,delta,pad as f32) {return Ok(false);}
        let mut behind=0;
        for (i,j,g) in self.candidate_groups(start,delta,pad as f32)? {
            for (k,face) in g.faces.iter().enumerate() {
                let [a,b,c]=face.vertices;
                let r=Vec3::splat(pad as f32);
                if query.probe.type_e_candidate_pat(face.native_surface).is_none()
                    || !a.min(b).min(c).cmple(start.max(start+delta)+r).all()
                    || !a.max(b).max(c).cmpge(start.min(start+delta)-r).all()
                    || jungle_vine_4018_shape_axis_clear(from,end,pad,face.vertices)
                {continue;}
                if i!=4 || !matches!((j,k),(46,5|12)|(47,1))
                    || (face.native_surface,face.native_flags)!=(3,0)
                    || !sphere_prefix_strictly_separated(end,end,pad,face.vertices)
                {return Ok(false);}
                let [a,b,c]=face.vertices.map(|v|v.as_dvec3());
                let Some(n)=(b-a).cross(c-a).try_normalize()else{return Ok(false);};
                if (from-a).dot(n)>=-0.03 || (end-from).dot(n)>=-0.1 {return Ok(false);}
                // Closest-point hyperplanes separate the entire edge
                // segment, not just vertices. A contained initial
                // radius moving strictly away is not a blocking clip.
                for (u,v) in [(a,b),(b,c),(c,a)] {
                    let axis=v-u;
                    let point=|p:DVec3|u+axis*((p-u).dot(axis)/axis.length_squared()).clamp(0.,1.);
                    let first=from-point(from);
                    if first.length()<pad && first.dot(end-from)>0.001 {continue;}
                    let gap=|axis:DVec3|axis.try_normalize().is_some_and(|dir|
                        [u,v].into_iter().all(|vertex|
                            (from-vertex).dot(dir).min((end-vertex).dot(dir))>pad));
                    if gap(from-point(from)) || gap(end-point(end)) {continue;}
                    let motion=end-from;
                    let base=from-u;
                    let (m2,e2,me,mw,ew)=(motion.length_squared(),axis.length_squared(),
                        motion.dot(axis),motion.dot(base),axis.dot(base));
                    let denom=m2*e2-me*me;
                    if denom>1e-12 {
                        let (t,k)=((me*ew-e2*mw)/denom,(m2*ew-me*mw)/denom);
                        // The infinite-line pair only proposes an
                        // axis; the finite *whole* edge and sweep must
                        // still be strictly separated along it.
                        if gap(base+motion*t-axis*k) {continue;}
                    }
                    return Ok(false);
                }
                behind+=1;
            }
        }
        Ok(behind>=1)
    }

    /// Candidate alternatives for the actual zero-cut lowered sphere.
    /// Exact raw edge Q15 packing is deliberately not reconstructed
    /// from the analytic finite-edge normal. Keep the small observed
    /// component interval and require all its directions to agree on
    /// terminal support instead of publishing a fabricated +0 normal.
    #[cfg(test)]
    pub(crate) fn a0_pool16_terminal_source(
        &self,center:Vec3,delta:Vec3
    )->Result<Option<(crate::uc1_player_graph::GroundDualContactRow,
        crate::uc1_player_graph::GroundDualContactRow)>>
    {
        use crate::uc1_player_graph::{GroundCollisionMove,GroundDualContactRow};
        if !self.turn_wrappers_covered || !center.is_finite() || !delta.is_finite()
            || self.primary_overlap(center,delta,0.52) {return Ok(None);}
        let start=center.as_dvec3();
        let mut actual=[None,None];
        for (i,j,g) in self.candidate_groups(center,Vec3::ZERO,0.002)? {
            for (k,face) in g.faces.iter().enumerate() {
                if GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(face.native_surface).is_none()
                    || sphere_prefix_strictly_separated(start,start,0.001,face.vertices)
                {continue;}
                let which=match (i,j,k) { (4,48,3)=>0,(4,46,12)=>1,_=>return Ok(None)};
                if (face.native_surface,face.native_flags)!=(3,0) {return Ok(None);}
                let Some((point,front,inside))=drop_nearest_at_start(start,face.vertices)else{return Ok(None);};
                let outward=start-point;
                let distance=outward.length();
                let Some(normal)=outward.try_normalize()else{return Ok(None);};
                let actual_geometry=if which==0 {
                    inside && (0.00015..0.00018).contains(&distance) && normal.dot(front)>0.99999
                }else{
                    !inside && (0.00035..0.00039).contains(&distance)
                        && normal.dot(delta.as_dvec3())< -0.2
                };
                if !actual_geometry {return Ok(None);}
                actual[which]=Some(GroundDualContactRow{slot:0,surface:3,
                    normal_q15:normal.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16),
                    point_offset:(-outward).as_vec3().to_array(),signed_score:(0.5-distance) as f32});
            }
        }
        let [Some(plate),Some(edge)]=actual else{return Ok(None);};
        Ok(Some((plate,edge)))
    }

    /// Only the later A0 lower finite PAT3 face. Determine the actual
    /// clipped center first and classify the signed receiver row
    /// separately; an endpoint slightly outside the physical radius
    /// can be an opposing accepted native row, not a no-hit.
    #[cfg(test)]
    pub(crate) fn a0_drop_late_3155_retry(&self,start:Vec3,delta:Vec3,late_full:bool)
        ->Result<Option<(crate::uc1_player_graph::GroundDualContactRow,[f32;3],f32)>>
    {
        use crate::uc1_player_graph::{GroundCollisionMove,GroundDualContactRow,GroundOrdinaryPrepared914};
        if !self.turn_wrappers_covered || !start.is_finite() || !delta.is_finite()
            || delta.y>=0. || self.primary_overlap(start,delta,0.52)
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
        {return Ok(None);}
        let Some(face)=self.islands.get(4).and_then(|i|i.groups.get(43)).and_then(|g|g.faces.get(11))
            .filter(|f|(f.native_surface,f.native_flags)==(3,0)) else{return Ok(None);};
        let Some(prepared)=GroundOrdinaryPrepared914::world(start.to_array(),delta.to_array())
        else{return Ok(None);};
        let [a,b,c]=face.vertices.map(|at|at.as_dvec3());
        let Some(n)=(b-a).cross(c-a).try_normalize()else{return Ok(None);};
        let from=start.as_dvec3();
        let direction=Vec3::from_array(prepared.unit).as_dvec3();
        let slope=n.dot(direction);
        let distance_to_plane=(from-a).dot(n);
        if slope>=0. || distance_to_plane<=0.50005 {return Ok(None);}
        let continued=(0.5-distance_to_plane)/slope;
        let metres=if late_full {
            let endpoint=from+direction*f64::from(prepared.distance);
            if (endpoint-a).dot(n)<0.50005 {return Ok(None);}
            prepared.distance
        }else{
            if !(0.03..f64::from(prepared.distance)).contains(&continued) {return Ok(None);}
            continued as f32
        };
        let Some((center,fraction))=prepared.clip_and_signed_fraction(metres)else{return Ok(None);};
        let end=Vec3::from_array(center);
        let Some((contact,front,true))=drop_nearest_at_start(end.as_dvec3(),face.vertices)
        else{return Ok(None);};
        let signed=(end.as_dvec3()-contact).dot(front);
        if late_full && !(0.50005..0.500995).contains(&signed)
            || !late_full && (signed-0.5).abs()>0.00001 {return Ok(None);}
        let pad=if late_full{0.50105}else{0.50003};
        for (i,j,group) in self.candidate_groups(start,end-start,0.52)? {
            for (k,other) in group.faces.iter().enumerate() {
                if (i,j,k)==(4,43,11)
                    || GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(other.native_surface).is_none()
                    || !a0_drop_face_bounds_overlap(start,end-start,other.vertices)
                {continue;}
                // An endpoint-only axis can rotate from the near
                // edge and give a false initial overlap. Test the
                // independent finite segment/triangle separating axes
                // with the *same* envelope, not a narrower radius.
                if !sphere_prefix_strictly_separated(from,end.as_dvec3(),pad,other.vertices)
                    && !jungle_vine_4018_shape_axis_clear(from,end.as_dvec3(),pad,other.vertices)
                {
                    eprintln!("Pool16 exact later competing feature not excluded: {i}/{j}/{k}, last={late_full}");
                    return Ok(None);
                }
            }
        }
        let q=front.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16);
        Ok(Some((GroundDualContactRow{slot:0,normal_q15:q,surface:3,
            point_offset:(contact-end.as_dvec3()).as_vec3().to_array(),signed_score:(0.5-signed) as f32},
            center,fraction)))
    }

    /// An independently disjoint wrapper cannot create initial clip
    /// or returned candidates. This also rejects unresolved type-5s.
    #[cfg(test)]
    pub(crate) fn a0_drop_entire_other_shape_clear(&self,start:Vec3,delta:Vec3)->Result<bool> {
        use crate::uc1_player_graph::GroundCollisionMove;
        if !self.turn_wrappers_covered || !start.is_finite() || !delta.is_finite()
            || self.primary_overlap(start,delta,0.52)
        {return Ok(false);}
        for (_,_,group) in self.candidate_groups(start,delta,0.52)? {
            for face in &group.faces {
                if !a0_drop_face_bounds_overlap(start,delta,face.vertices)
                    || GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(face.native_surface).is_none()
                    || jungle_vine_4018_shape_axis_clear(start.as_dvec3(),(start+delta).as_dvec3(),
                        0.50003,face.vertices)
                {continue;}
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// For the later retry that contains no raw rows, prove both
    /// facts: physical sweep clearance and a final endpoint outside
    /// all signed score candidates. The latter does *not* follow from
    /// physical clearance alone (original +53 third was a counterexample).
    #[cfg(test)]
    pub(crate) fn a0_drop_late_miss_at_endpoint(&self,start:Vec3,delta:Vec3)->Result<bool>{
        use crate::uc1_player_graph::{GroundCollisionMove,GroundOrdinaryPrepared914};
        if !self.a0_drop_entire_other_shape_clear(start,delta)?{return Ok(false);}
        let Some(prepared)=GroundOrdinaryPrepared914::world(start.to_array(),delta.to_array())
        else{return Ok(false);};
        let Some((end,_))=prepared.clip_and_signed_fraction(prepared.distance)else{return Ok(false);};
        let end=Vec3::from_array(end);
        if self.primary_overlap(end,Vec3::ZERO,0.52){return Ok(false);}
        for (_,_,group) in self.candidate_groups(end,Vec3::ZERO,0.52)? {
            for face in &group.faces {
                if GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(face.native_surface).is_some()
                    && !sphere_prefix_strictly_separated(end.as_dvec3(),end.as_dvec3(),0.50105,face.vertices)
                {return Ok(false);}
            }
        }
        Ok(true)
    }

    /// Verify the second lower worker's *initial* cut followed by all
    /// candidates separating at that cropped endpoint. The untrimmed
    /// delta really meets later PAT4; treating that generic hit as
    /// the stock result would be wrong.
    #[cfg(test)]
    pub(crate) fn a0_drop_second_lower_separates(&self,start:Vec3,delta:Vec3)->Result<bool> {
        use crate::uc1_player_graph::GroundCollisionMove;
        if !self.turn_wrappers_covered || !start.is_finite() || !delta.is_finite()
            || self.primary_overlap(start,delta,0.52)
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
        {return Ok(false);}
        let Some(group)=self.islands.get(4).and_then(|i|i.groups.get(43))else{return Ok(false);};
        let center=start.as_dvec3();
        let overlap=[11,10].into_iter().any(|index|group.faces.get(index)
            .filter(|f|(f.native_surface,f.native_flags)==(3,0))
            .and_then(|f|drop_nearest_at_start(center,f.vertices))
            .is_some_and(|(point,n,interior)|interior && (0.1..0.499).contains(&(center-point).dot(n))));
        if !overlap {return Ok(false);}
        let mut count=0;
        for (i,j,g) in self.candidate_groups(start,Vec3::ZERO,0.52)? {
            for face in &g.faces {
                if !a0_drop_face_bounds_overlap(start,Vec3::ZERO,face.vertices)
                    || GroundCollisionMove::WORLD_MOTION.type_e_candidate_pat(face.native_surface).is_none()
                    || sphere_prefix_strictly_separated(center,center,0.50003,face.vertices)
                {continue;}
                if i!=4 || !(43..=52).contains(&j)
                    || (face.native_surface,face.native_flags)!=(3,0)
                {return Ok(false);}
                let Some((p,n,interior))=drop_nearest_at_start(center,face.vertices) else{return Ok(false);};
                let axis=center-p;
                // A finite edge whose two adjacent raw faces straddle
                // this center still separates along its own closest
                // point normal. Winding is relevant to a face, not a
                // replacement normal for the proved shell edge.
                // Keep exact raw PAT and require a margin beyond Q15.
                if interior && axis.dot(n)<=0.02 || axis.dot(delta.as_dvec3())<=0.0005 {return Ok(false);}
                count+=1;
            }
        }
        Ok((4..=32).contains(&count))
    }
}

/// For a flat front-facing plane the sphere cross-section at the
/// known height is a disk. Demand the entire swept disk to be strictly
/// inside the triangle (face-only), or strictly beyond one edge on
/// both endpoints (no feature). Every signed edge is affine along
/// the horizontal center segment; endpoints bound the entire sweep.
fn flat_interior_or_excluded(start:Vec3,end:Vec3,face:[Vec3;3],radius:f32)->bool {
    let [a,b,c]=face;
    let area=|p:Vec3,q:Vec3,point:Vec3|{
        let dx=f64::from(q.x)-f64::from(p.x);
        let dz=f64::from(q.z)-f64::from(p.z);
        let x=f64::from(point.x)-f64::from(p.x);
        let z=f64::from(point.z)-f64::from(p.z);
        (dz*x-dx*z,dx.hypot(dz))
    };
    if a.y!=b.y || a.y!=c.y || area(a,b,c).0<=0. {return false;}
    let height=f64::from(start.y)-f64::from(a.y);
    let radius=f64::from(radius);
    if !(0. ..radius).contains(&height) {return false;}
    // Round the planar radius outward by a tiny numerical guard;
    // this only rejects more candidates, never pretends solver bias.
    let r=(radius*radius-height*height).sqrt()+1e-7;
    let mut inside=true;
    for (p,q) in [(a,b),(b,c),(c,a)] {
        let (begin,len)=area(p,q,start);
        let (finish,_)=area(p,q,end);
        if begin.max(finish) < -r*len {return true;}
        inside &= begin.min(finish)>r*len;
    }
    inside
}

/// Exact ordered stock plane and Type-E packet tags. Geometry and
/// ownership are checked separately; no generic seam assumption.
fn stock_dive_deck_face_pair(faces:&[Face])->Option<[Vec3;4]> {
    let (inside,outside)=(faces.get(2)?,faces.get(3)?);
    let [a,b,c]=inside.vertices;
    let [d,e,f]=outside.vertices;
    let y=0.650390625;
    ([a,b,c,f]==[
        Vec3::new(-6.17919921875,y,8.7626953125),
        Vec3::new(-6.19873046875,y,10.5712890625),
        Vec3::new(6.16748046875,y,10.5712890625),
        Vec3::new(6.1455078125,y,8.7626953125),
    ] && (d,e)==(a,c) && [inside,outside].iter().all(|face|
        (face.native_surface,face.native_flags)==(0x17,0))).then_some([a,b,c,f])
}

fn dive_deck_signed_gap(p:Vec3,q:Vec3,r:Vec3)->f64 {
    let (x,z)=(f64::from(q.x)-f64::from(p.x),f64::from(q.z)-f64::from(p.z));
    let (rx,rz)=(f64::from(r.x)-f64::from(p.x),f64::from(r.z)-f64::from(p.z));
    (z*rx-x*rz)/x.hypot(z)
}

/// Stock flat deck packet 4/14/2+3: 5F6618 scores the one staged
/// diagonal edge from its initial closest point, not from the nearer
/// requested endpoint. The co-packet floor row is tangent. This gate
/// only covers that exact mounted pair on its approach side, clear
/// of the edge endpoints and other features, without crossing it.
fn stock_dive_fr_initial_edge_rejected(start:Vec3,end:Vec3, faces:&[Face])->bool {
    let Some([a,b,c,f])=stock_dive_deck_face_pair(faces) else{return false;};
    if start.y!=a.y+0.5 || end.y!=start.y {return false;}
    let gap=dive_deck_signed_gap;
    // The other edges stay outside the inflated sqrt(.51²-.5²)
    // slice, and the unchanged lane order fixes the facing. The extra
    // fraction admits neither multi-feature nor finite vertex cases.
    const STAGE_DISC_GUARD:f64=0.102;
    if [(a,b),(b,c),(c,f),(f,a)].into_iter().any(|(p,q)|
        gap(p,q,start).min(gap(p,q,end))<=STAGE_DISC_GUARD)
    {return false;}
    let (before,after)=(gap(c,a,start),gap(c,a,end));
    // 301DB8 accepts only > -.001. Reserve another .001 for
    // numerical guard, as in the full-segment bound. Keep crossing
    // and different directions unresolved even when a directed
    // original sample happened to reject those as well.
    after>0. && after<before && before<STAGE_DISC_GUARD && before.hypot(0.5)>0.502
}

#[derive(Debug)]
pub(crate) struct FaceGroup {
    minimum: Vec3,
    maximum: Vec3,
    pub(crate) faces: Vec<Face>,
}

impl FaceGroup {
    fn overlaps(&self, minimum: Vec3, maximum: Vec3) -> bool {
        self.minimum.cmple(maximum).all() && self.maximum.cmpge(minimum).all()
    }
}

#[derive(Debug)]
pub(crate) struct Island {
    pub(crate) groups: Vec<FaceGroup>,
}

#[allow(dead_code)]
#[derive(Debug, Default)]
pub(crate) struct Background {
    pub(crate) islands: Vec<Island>,
    primary: Vec<Primary>,
    // Only the strict 3986 emptiness certificate requires whole wrapper
    // coverage. Leave existing primary/camera support semantics alone.
    turn_wrappers_covered: bool,
}

#[derive(Debug)]
struct Primary {
    minimum: Vec3,
    maximum: Vec3,
    water: Option<Vec<[Vec3; 3]>>,
}

fn vec3(p: &Loaded, at: usize) -> Result<Vec3> {
    let value = Vec3::new(p.f32(at)?, p.f32(at + 4)?, p.f32(at + 8)?);
    ensure!(value.is_finite(), "non-finite UC1 background position");
    Ok(value)
}

// Type-5 native water payload: part positions +20, independent plane
// stream +28, triangle index records +36 (18 bytes), PAT words +40.
// Validation deliberately does not extrapolate to an arbitrary type-5 mesh.
fn read_water_part(p: &Loaded, part: usize, positions: usize, nv: usize, origin: Vec3)
    -> Result<Vec<[Vec3; 3]>>
{
    let nt = p.u32(part + 4)? as usize;
    ensure!(nt > 0 && nt <= MAX_FACES, "invalid UC1 water triangle count");
    let triangles = range(p, part + 36, nt, 18)?;
    let planes = range(p, part + 28, nt, 16)?;
    let pats = range(p, part + 40, nt, 4)?;
    let vertices = (0..nv).map(|i|vec3(p,positions + 12*i)).collect::<Result<Vec<_>>>()?;
    let mut out = Vec::with_capacity(nt);
    for i in 0..nt {
        ensure!(p.u32(pats + i*4)? == 0x4000, "not an explicitly tagged native water part");
        let t = triangles + i*18;
        let vertex = |j: usize| -> Result<Vec3> {
            vertices.get(usize::from(p.u16(t + 2*j)?)).copied()
                .ok_or_else(||anyhow::anyhow!("invalid UC1 water vertex index"))
        };
        let face = [vertex(0)?,vertex(1)?,vertex(2)?];
        let normal = vec3(p,planes + i*16)?;
        let d = p.f32(planes + i*16 + 12)?;
        ensure!(d.is_finite() && (normal.length_squared()-1.).abs() < 0.001
            && (face[1]-face[0]).cross(face[2]-face[0]).normalize_or_zero().dot(normal) > 0.999
            && face.iter().all(|v|(normal.dot(*v)+d).abs()<0.001),
            "UC1 water triangle disagrees with its original plane");
        out.push(face.map(|v|v + origin));
    }
    Ok(out)
}

fn range(p: &Loaded, at: usize, count: usize, stride: usize) -> Result<usize> {
    let begin = p.ptr(at)?;
    let end = count.checked_mul(stride).and_then(|n| begin.checked_add(n));
    ensure!(
        end.is_some_and(|end| end <= p.directory.texture_base as usize),
        "UC1 background array outside native pages"
    );
    Ok(begin)
}

/// Conservative line-vs-decoded-triangle negative. Use all known
/// authored faces, including unknown category/PAT, and reject near
/// touch or degenerate cases. This cannot report a native hit/fraction.
fn ordinary_los_face_disjoint(from: Vec3, to: Vec3, face: [Vec3; 3]) -> bool {
    const PAD: f64 = 0.001;
    let [a,b,c]=face.map(|x| x.as_dvec3());
    let (p,q)=(from.as_dvec3(),to.as_dvec3());
    let pad=glam::DVec3::splat(PAD);
    if (p.min(q)-pad).cmpgt(a.max(b).max(c)).any()
        || (p.max(q)+pad).cmplt(a.min(b).min(c)).any()
    {return true;}
    let Some(n)=(b-a).cross(c-a).try_normalize() else{return false};
    let distances=[(p-a).dot(n),(q-a).dot(n)];
    if distances.iter().all(|&d|d>PAD) || distances.iter().all(|&d|d< -PAD) {return true;}
    let [d0,d1]=distances;
    if d0.abs()<=PAD || d1.abs()<=PAD || d0.signum()==d1.signum() {return false;}
    let crossing=p+(q-p)*(d0/(d0-d1));
    [(a,b),(b,c),(c,a)].into_iter().any(|(v,w)|{
        let side=(w-v).cross(crossing-v).dot(n);
        side < -PAD*(w-v).length()
    })
}

#[test]
fn uc1_ordinary_los_geometry_cut_rejects_touches_and_keeps_face_order_independent() {
    let face=[Vec3::ZERO,Vec3::X,Vec3::Z];
    let p=|x,y,z|Vec3::new(x,y,z);
    assert!(!ordinary_los_face_disjoint(p(0.2,1.,0.2),p(0.2,-1.,0.2),face));
    assert!(!ordinary_los_face_disjoint(p(0.5,1.,0.5),p(0.5,-1.,0.5),face));
    assert!(!ordinary_los_face_disjoint(p(0.5,0.,0.5001),p(0.5,-1.,0.5001),face));
    assert!(ordinary_los_face_disjoint(p(0.8,1.,0.8),p(0.8,-1.,0.8),face));
    assert!(ordinary_los_face_disjoint(p(0.8,-1.,0.8),p(0.8,1.,0.8),[face[2],face[0],face[1]]));
    assert!(ordinary_los_face_disjoint(p(0.2,0.1,0.3),p(0.3,0.1,0.2),face));
}

#[allow(dead_code)]
impl Background {
    /// D12 original Jungle A1 decoded-background-only closure. Use all
    /// Type-E and type-5 geometry as a superset of real shot admission.
    pub(crate) fn ordinary_los_jungle_background_disjoint(
        &self,source:&str,from:Vec3,to:Vec3,
    )->Result<Option<bool>> {
        ensure!(from.is_finite() && to.is_finite() && from.distance_squared(to)>1e-6,
            "invalid ordinary original sight segment");
        let exact = match source {
            "jungle-a-1"=>self.islands.len()==56 && self.primary.len()==3
                && self.primary.iter().all(|p|p.water.is_some())
                && self.islands.iter().flat_map(|island|&island.groups)
                    .map(|group|group.faces.len()).sum::<usize>()==31344,
            "jungle-a-1-ingame"=>self.islands.is_empty() && self.primary.is_empty(),
            _=>false,
        };
        if !exact || !self.turn_wrappers_covered {return Ok(None);}
        let pads=0.001;
        let lo=from.min(to)-Vec3::splat(pads);
        let hi=from.max(to)+Vec3::splat(pads);
        let terrain=self.islands.iter().flat_map(|i|&i.groups)
            .filter(|g|g.overlaps(lo,hi))
            .all(|g|g.faces.iter().all(|f|ordinary_los_face_disjoint(from,to,f.vertices)));
        let water=self.primary.iter()
            .filter(|p|p.minimum.cmple(hi).all() && p.maximum.cmpge(lo).all())
            .all(|p|p.water.as_ref().is_some_and(|triangles|
                triangles.iter().all(|&t|ordinary_los_face_disjoint(from,to,t))));
        Ok(Some(terrain && water))
    }

    // The west A0 direct-Continue scope mounts these exact four packages.
    // Empty can only mean a verified empty authored wrapper.
    fn a0_treasure_background_matches(&self, source: &str) -> bool {
        let count=||self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>();
        self.turn_wrappers_covered && match source {
            "jungle-a-0"=>self.islands.len()==9 && self.primary.is_empty() && count()==5752,
            "jungle-a-1"=>self.islands.len()==56 && self.primary.len()==3
                && self.primary.iter().all(|p|p.water.is_some()) && count()==31344,
            "jungle-a-0-ingame"|"jungle-a-1-ingame"|"world-1"|"world-1-ingame"
                |"sky-jungle"|"sky-jungle-ingame"=>self.islands.is_empty() && self.primary.is_empty(),
            _=>false,
        }
    }

    /// Geometry-only positive certificate: exactly one finite Type-E
    /// face can participate, its interior covers the whole horizontal
    /// query cross-section, and both staged and real sphere radii enter
    /// its front from outside. A seam, edge, unknown body or conflicting
    /// source is not an accepted support receipt. The stock xz/yaw
    /// input and the actual stationary body's prior Support are separate.
    pub(crate) fn a0_treasure_support_interior(
        &self, source:&str, contact_root:Vec3,
        query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<Option<crate::uc1_player_graph::GroundSupportHit>>> {
        use crate::uc1_player_graph::{GroundCollisionMove,GroundSupportHit};
        let probe=query.probe;
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        if !self.a0_treasure_background_matches(source)
            || ![false,true].into_iter().any(|prior|
                GroundCollisionMove::support_at(contact_root.to_array(),prior)==Some(query))
        {return Ok(None);}
        let end=start+delta;
        // This is an outward bounding margin, not the hit radius used
        // below. It rules out alternative edge/vertex contact modes.
        let bound=probe.radius+TYPE_E_SPHERE_STAGE_PAD+0.0001;
        let lo=start.min(end)-Vec3::splat(bound);
        let hi=start.max(end)+Vec3::splat(bound);
        if self.primary_overlap(start,delta,bound){return Ok(None);}
        let mut resolved=None;
        for (_,_,group) in self.candidate_groups(start,delta,bound)? {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if !a.min(b).min(c).cmple(hi).all() || !a.max(b).max(c).cmpge(lo).all(){continue;}
                let pat=face.native_surface;
                let signed=[(a,b),(b,c),(c,a)].map(|(u,v)|(v-u).cross(contact_root-u).y);
                let inside=signed.iter().all(|s|*s>0.) || signed.iter().all(|s|*s<0.);
                let rim=[(a,b),(b,c),(c,a)].map(|(u,v)|{
                    let edge=(v-u).with_y(0.);
                    let x=(contact_root-u).with_y(0.);
                    let t=if edge.length_squared()>0. {(x.dot(edge)/edge.length_squared()).clamp(0.,1.)}else{0.};
                    (x-t*edge).length()
                }).into_iter().fold(f32::INFINITY,f32::min);
                if rim<=bound{return Ok(None);}
                if !inside {continue;}
                let Some(normal)=(b-a).cross(c-a).try_normalize() else{return Ok(None);};
                let d0=normal.dot(start-a);
                let d1=normal.dot(end-a);
                if source!="jungle-a-0" || resolved.is_some() || normal.y<=0.401
                    || d0<=bound || d1>=probe.radius-0.0001
                    || normal.dot(contact_root-a).abs()>0.00001
                    || probe.type_e_candidate_pat(pat)!=Some(pat) || pat&(1<<7)!=0
                {return Ok(None);}
                // 5FDE8C…5FDF38: signed vctsxs scale/truncation
                // then signed halfword saturation. Only the supported
                // 2E0460 Y-sign/threshold survives this certificate.
                let y=((normal.y*32768.).trunc().clamp(-32768.,32767.))/32768.;
                resolved=Some(GroundSupportHit{native_pat:pat.into(),normal_y:y});
            }
        }
        Ok(Some(resolved))
    }

    /// BCAS20024 western A0 ordinary 28834C.. state, for the mounted
    /// four concrete levels only. Certifies strict separation from the
    /// decoded backgrounds, never an actual GameObject/foreground miss.
    #[allow(dead_code)]
    pub(crate) fn a0_treasure_pickup_background_clear(
        &self, source:&str, from:Vec3, delta:Vec3,
    )->Result<Option<bool>> {
        ensure!(from.is_finite() && delta.is_finite() && delta.y==0.
            && delta.length_squared()>1e-8,"invalid original west A0 collectible sweep");
        if !self.a0_treasure_background_matches(source) {return Ok(None);}
        let expanded=0.1+2.*TYPE_E_SPHERE_STAGE_PAD;
        let to=from+delta;
        let low=from.min(to)-Vec3::splat(expanded);
        let high=from.max(to)+Vec3::splat(expanded);
        if self.primary_overlap(from,delta,expanded){return Ok(Some(false));}
        for (_,_,group) in self.candidate_groups(from,delta,expanded)? {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if !a.min(b).min(c).cmple(high).all() || !a.max(b).max(c).cmpge(low).all() {continue;}
                let Some(n)=(b-a).cross(c-a).try_normalize() else{return Ok(Some(false));};
                let d0=n.dot(from-a); let d1=n.dot(to-a);
                // A whole segment is on the same far side of a face's
                // plane iff both endpoints are. Uncertain line/edge
                // contacts retain the original query; no false-clear.
                let limit=expanded+0.001;
                if !((d0>limit && d1>limit)||(d0< -limit && d1< -limit)) {
                    return Ok(Some(false));
                }
            }
        }
        Ok(Some(true))
    }

    /// A strict negative for the original Jungle A1 background portion
    /// of the 28834C/301500 single-sphere item-visibility scan. The live
    /// actor registry, foreground and other native shape owners remain
    /// outside this result. In particular this is not the complete
    /// 301120 -1 return, so never pass it to the object selector by itself.
    pub(crate) fn jungle_pickup_visibility_cut(
        &self, source:&str, from:Vec3, delta:Vec3, radius:f32,
        pairs:[u32;2], pats:[u16;2], tolerance:f32,
    )->Result<bool> {
        ensure!(radius==0.1 && pairs==[0x312,0] && pats==[0,0]
            && tolerance==0. && delta.y==0., "not an ordinary original Jungle pickup query");
        let wrapper_matches=match source {
            "jungle-a-1" => self.islands.len()==56 && self.primary.len()==3
                && self.primary.iter().all(|p|p.water.is_some())
                && self.islands.iter().flat_map(|island| &island.groups)
                    .map(|group|group.faces.len()).sum::<usize>()==31344,
            "jungle-a-1-ingame" => self.islands.is_empty() && self.primary.is_empty(),
            _ => false,
        };
        if !wrapper_matches || !self.turn_wrappers_covered {return Ok(false);}
        // This is only an outward geometry cut. Use a larger envelope
        // than the Type-E staging radius and retain *all* face PATs;
        // do not assign a distance/contact score or treat it as a hit.
        let expanded=radius+2.*TYPE_E_SPHERE_STAGE_PAD;
        let low=from.min(from+delta)-Vec3::splat(expanded);
        let high=from.max(from+delta)+Vec3::splat(expanded);
        let groups=self.candidate_groups(from,delta,expanded)?;
        if self.primary_overlap(from,delta,expanded) {return Ok(false);}
        for (_,_,g) in groups {
            if g.faces.iter().any(|f| {
                let [a,b,c]=f.vertices;
                a.min(b).min(c).cmple(high).all() && a.max(b).max(c).cmpge(low).all()
            }) {return Ok(false);}
        }
        Ok(true)
    }

    /// 537190..537348 validates the wrapper's optional +12 type-8/11
    /// header; 53682c..536834 and 536cf0..536d40 read its matching
    /// +12 descriptor table and +16 shape pointers. A shape is admitted
    /// only by its own explicit type, never from a nearby render item.
    pub(crate) fn read(p: &Loaded, origin: Vec3) -> Result<Self> {
        ensure!(origin.is_finite(), "invalid UC1 background package origin");
        let mut islands = Vec::new();
        let mut primary = Vec::new();
        let mut total = 0usize;
        let mut wrappers = 0usize;
        let mut background_items = 0usize;
        let mut turn_wrappers_covered = true;
        for item in p
            .directory
            .items
            .iter()
            .filter(|i| i.kind == "COLLISION_DATA_BACKGROUND")
        {
            background_items += 1;
            let wrapper = item.payload_offset as usize;
            // Paged subordinate arrays reuse the directory kind.
            if p.u32(wrapper)? != 0x2001 {
                continue;
            }
            wrappers += 1;
            // The three measured opening packages leave the other
            // registration slot empty. An undocumented partition may
            // not be silently counted as clear by this probe.
            turn_wrappers_covered &= p.u32(wrapper + 8)? == 0;
            if p.u32(wrapper + 4)? != 0 {
                let raw = range(p, wrapper + 4, 1, 124)?;
                // The resident Dive Boat ocean and temple water have
                // primary type 5. Keep their own geometry extent even
                // when the current probe targets only the type-E deck.
                ensure!(p.u32(raw)? == 5, "unverified UC1 primary background shape");
                let count = p.u32(raw + 64)? as usize;
                ensure!(
                    count <= MAX_ISLANDS - primary.len(),
                    "UC1 type-5 part limit"
                );
                if count > 0 {
                    let parts = range(p, raw + 120, count, 208)?;
                    for i in 0..count {
                        let part = parts + i * 208;
                        let count = p.u32(part)? as usize;
                        ensure!(count > 0 && count <= MAX_FACES, "UC1 type-5 vertex count");
                        let positions = range(p, part + 20, count, 12)?;
                        let mut minimum = Vec3::splat(f32::INFINITY);
                        let mut maximum = -minimum;
                        for j in 0..count {
                            let point = vec3(p, positions + j * 12)? + origin;
                            minimum = minimum.min(point);
                            maximum = maximum.max(point);
                        }
                        // 537238..5372a0 examines native part+40 PAT.
                        // All installed Dive Boat water faces carry 0x4000,
                        // causing dedicated Water registration, not type-E.
                        // 54f390/3cc/3e4 puts it in category 0x10.
                        let water = read_water_part(p, part, positions, count, origin).ok();
                        primary.push(Primary { minimum, maximum, water });
                    }
                }
            }
            if p.u32(wrapper + 12)? == 0 {
                continue;
            }
            let aux = range(p, wrapper + 12, 1, 24)?;
            if p.u32(aux)? != 8 || p.u32(aux + 4)? != 11 {
                turn_wrappers_covered = false;
                continue;
            }
            let count = p.u32(aux + 8)? as usize;
            ensure!(
                count <= MAX_ISLANDS - islands.len(),
                "UC1 background island limit"
            );
            if count == 0 {
                continue;
            }
            let manifest = range(p, aux + 12, count, 16)?;
            let pointers = range(p, aux + 16, count, 4)?;
            for i in 0..count {
                let shape = range(p, pointers + i * 4, 1, 104)?;
                ensure!(
                    p.u32(shape)? == 0xe,
                    "unknown UC1 background auxiliary shape"
                );
                let record = range(p, shape + 88, 1, 16)?;
                ensure!(
                    p.ptr(manifest + 16 * i + 8)? == p.ptr(record + 8)?
                        && p.ptr(manifest + 16 * i + 12)? == p.ptr(record + 12)?,
                    "UC1 background auxiliary registration disagrees with its shape"
                );
                let face_count = p.u32(record)? as usize;
                let group_count = p.u32(record + 4)? as usize;
                ensure!(
                    group_count > 0 && group_count <= face_count && face_count <= MAX_FACES - total,
                    "UC1 background face count"
                );
                total += face_count;
                let groups = range(p, record + 8, group_count, 32)?;
                let flags = range(p, shape + 100, face_count, 2)?;
                let mut decoded = Vec::with_capacity(group_count);
                let mut face_offset = 0usize;
                for j in 0..group_count {
                    let at = groups + j * 32;
                    let minimum = vec3(p, at)?;
                    let maximum = vec3(p, at + 16)?;
                    let count = p.u32(at + 12)? as usize;
                    ensure!(
                        minimum.cmple(maximum).all()
                            && count > 0
                            && count <= face_count - face_offset
                            && count % LANES == 0,
                        "invalid UC1 background face group"
                    );
                    let packets = range(p, at + 28, count / LANES, FACE_PACKET)?;
                    let mut faces = Vec::with_capacity(count);
                    for k in 0..count {
                        let byte = packets + (k / LANES) * FACE_PACKET + (k % LANES) * 2;
                        let vector = |offset: usize, sign: bool| -> Result<Vec3> {
                            let read = |c: usize| -> Result<f32> {
                                let raw = p.u16(byte + offset + 16 * c)?;
                                Ok(if sign { raw as i16 as f32 } else { raw as f32 } * FIXED_SCALE)
                            };
                            Ok(Vec3::new(read(0)?, read(1)?, read(2)?))
                        };
                        // PPC 53b584..53b79c decodes 8 lanes per group:
                        // unsigned vertex relative to group min, followed
                        // by signed B−A and C−A. vc(f)ux/sx shift 11.
                        let a = minimum + vector(0, false)?;
                        let vertices = [a, a + vector(48, true)?, a + vector(96, true)?];
                        ensure!(
                            vertices
                                .iter()
                                .all(|v| minimum.cmple(*v).all() && maximum.cmpge(*v).all()),
                            "UC1 decoded face outside its original broadphase bounds"
                        );
                        faces.push(Face {
                            vertices: vertices.map(|v| v + origin),
                            native_surface: p.u16(byte + 144)?,
                            native_flags: p.u16(flags + 2 * (face_offset + k))?,
                        });
                    }
                    face_offset += count;
                    decoded.push(FaceGroup {
                        minimum: minimum + origin,
                        maximum: maximum + origin,
                        faces,
                    });
                }
                ensure!(
                    face_offset == face_count,
                    "UC1 background group sum does not equal registered face count"
                );
                islands.push(Island { groups: decoded });
            }
        }
        // A mapped retail package with no collision-directory rows
        // (e.g. dive-wide and both sky packages) is a known empty
        // background. A default value or orphan pager rows are not.
        Ok(Self { islands, primary,
            turn_wrappers_covered: (wrappers > 0 || background_items == 0) && turn_wrappers_covered })
    }

    /// A primary broadphase miss can exclude water geometry here.
    /// Overlap is unresolved: never relabel it a type-E hit or miss.
    pub(crate) fn primary_overlap(&self, from: Vec3, delta: Vec3, radius: f32) -> bool {
        let min = from.min(from + delta) - Vec3::splat(radius);
        let max = from.max(from + delta) + Vec3::splat(radius);
        self.primary
            .iter()
            .any(|part| part.minimum.cmple(max).all() && part.maximum.cmpge(min).all())
    }

    #[cfg(test)]
    pub(crate) fn original_water_faces(&self) -> Option<usize> {
        self.primary.iter().try_fold(0usize, |total, part| Some(total + part.water.as_ref()?.len()))
    }

    /// Conservative stock geometry census for a given sphere envelope.
    /// This predicate is deliberately not a total world-query receipt:
    /// primary water/background and foreground owners are separate.
    pub(crate) fn candidate_groups(
        &self,
        from: Vec3,
        delta: Vec3,
        radius: f32,
    ) -> Result<impl Iterator<Item = (usize, usize, &FaceGroup)>> {
        ensure!(
            radius.is_finite()
                && radius >= 0.
                && from.is_finite()
                && delta.is_finite()
                && (from + delta).is_finite(),
            "invalid UC1 camera search volume"
        );
        let min = from.min(from + delta) - Vec3::splat(radius);
        let max = from.max(from + delta) + Vec3::splat(radius);
        Ok(self
            .islands
            .iter()
            .enumerate()
            .flat_map(move |(i, island)| {
                island
                    .groups
                    .iter()
                    .enumerate()
                    .filter(move |(_, group)| group.overlaps(min, max))
                    .map(move |(j, group)| (i, j, group))
            }))
    }

    /// Conservative emptiness of the *mounted background* for one of
    /// the native 3986 pre-steering sweeps. This is deliberately not a
    /// PlayerCollision miss: the caller still needs coverage of every
    /// foreground, moving body and independently registered partition.
    pub(crate) fn known_background_clear_of_turn_probe(&self,
        sweep:crate::uc1_player_graph::GroundCollisionWorldSweep)->Result<bool>
    {
        let probe=sweep.probe;
        let start=Vec3::from_array(sweep.sphere_center);
        let delta=Vec3::from_array(sweep.delta);
        ensure!(probe.query_word==3986 && probe.surface_filter()==(0x0400,0)
            && probe.radius==0.2 && probe.tolerance==0. && delta.y==0.,
            "not the UC1 original pre-steering sphere request");
        let groups=self.candidate_groups(start,delta,probe.radius)?;
        if !self.turn_wrappers_covered || self.primary_overlap(start,delta,probe.radius) {
            return Ok(false);
        }
        let margin=Vec3::splat(probe.radius);
        let lo=start.min(start+delta)-margin;
        let hi=start.max(start+delta)+margin;
        let mask=FaceFilter::for_ground_probe(probe);
        // No closest-point approximation: admit only disjoint bounds
        // or the original raw per-face mask rejecting the entire set.
        for (_,_,group) in groups {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if mask.admits(face.native_surface)
                    && a.min(b).min(c).cmple(hi).all()
                    && a.max(b).max(c).cmpge(lo).all()
                {return Ok(false);}
            }
        }
        Ok(true)
    }

    /// Original Pool 16 top fit (3986) or early part of the distinct
    /// F12 support sweep; complete per-package coverage only. No
    /// accepted contact is manufactured: all faces must provably be
    /// outside the inflated sweep, whether or not its native mask
    /// would have admitted the face.
    pub(crate) fn uc1_medium_climb_prefix_clear(&self,
        sweep:crate::uc1_player_graph::ClimbSphere)->Result<bool>
    {
        let (fraction,radius)=match (sweep.category,sweep.radius) {
            (0x0f92,r) if r==0.2 => (1.,0.22),
            (0x0f12,r) if r==0.16 => (0.0851,0.18),
            _=>anyhow::bail!("not original UC1 medium-climb sphere"),
        };
        let from=sweep.center;
        let delta=sweep.delta*fraction;
        ensure!(from.is_finite() && delta.is_finite() && delta.length_squared()>0.,
            "invalid original UC1 medium-climb segment");
        if !self.turn_wrappers_covered || self.primary_overlap(from,delta,radius) {
            return Ok(false);
        }
        let pad=Vec3::splat(radius);
        let lo=from.min(from+delta)-pad;
        let hi=from.max(from+delta)+pad;
        for (_,_,group) in self.candidate_groups(from,delta,radius)? {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if a.min(b).min(c).cmple(hi).all() && a.max(b).max(c).cmpge(lo).all()
                    && !crate::ground::uc1_foreground_diagonal_separates(from,delta,radius,face.vertices)
                    && !crate::ground::uc1_foreground_feature_axes_separate(from,delta,radius,face.vertices)
                {return Ok(false);}
            }
        }
        Ok(true)
    }

    /// Conservative original 914 dual-reducer admission for one sphere.
    /// 301D78 matches the native sphere slot; 301DF0..301E20 requires
    /// the selected Q15 contact normal dot requested delta to be
    /// strictly negative. An exact horizontal face interior cannot
    /// win a horizontal request. This is not true of the face's edges
    /// or its vertices. Neither an AABB-overlap nor support probe
    /// positivity provides that proof.
    #[allow(dead_code)]
    pub(crate) fn known_background_nonblocking_for_flat_dual_motion(
        &self, sweep:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<bool> {
        self.flat_dual_motion_bound(sweep,false)
    }

    /// Ordinary CPU dual-sphere only. In the original Type-E kernel
    /// staged +.01 vectors (5F69A4/6A6C) cull features, but +16400
    /// holds the distinct unpadded sum used by 5FDEC0/C8. An ordinary
    /// even header masks the second W to zero at 5FEFEC/5FF008.
    /// The dual reducer rejects score <= -.001 at 301DB4/BC.
    /// Never certify a true crossing or a different packet policy.
    pub(crate) fn known_dive_fr_nonblocking_ordinary_score(
        &self,sweep:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<bool> {
        self.flat_dual_motion_bound(sweep,true)
    }

    /// Exact original flat deck event near the mounted Dive FR
    /// crossing. Type-E's first tangent face clips its local candidate
    /// travel to zero (5FBBAC/5FBC24). The following finite diagonal
    /// edge event uses the start projection, not the sweep end.
    /// Admits only this near crossing and its shallow upward retries.
    /// A caller must still prove the separate dynamic partition,
    /// exact title/owner, and the other shape's complete result.
    pub(crate) fn known_dive_fr_zero_time_edge(
        &self,sweep:crate::uc1_player_graph::GroundCollisionWorldSweep,deck:bool,
    )->Result<Option<Option<crate::uc1_player_graph::GroundDualContactRow>>> {
        use crate::uc1_player_graph::{GroundCollisionMove,GroundDualContactRow};
        let start=Vec3::from_array(sweep.sphere_center);
        let delta=Vec3::from_array(sweep.delta);
        let end=start+delta;
        if sweep.probe!=GroundCollisionMove::WORLD_MOTION || !(0. ..=0.002).contains(&delta.y)
            || !self.turn_wrappers_covered
        {return Ok(None);}
        if self.primary_overlap(start,delta,sweep.probe.radius+sweep.probe.tolerance)
        {return Ok(None);}
        let stage_r=sweep.probe.radius+TYPE_E_SPHERE_STAGE_PAD;
        let (lo,hi)=(start.min(end)-Vec3::splat(stage_r),start.max(end)+Vec3::splat(stage_r));
        let filter=FaceFilter::for_ground_probe(sweep.probe);
        let mut found=None;
        for (island,index,group) in self.candidate_groups(start,delta,stage_r)? {
            for (lane,face) in group.faces.iter().enumerate() {
                let [a,b,c]=face.vertices;
                if !filter.admits(face.native_surface) || !a.min(b).min(c).cmple(hi).all()
                    || !a.max(b).max(c).cmpge(lo).all() {continue;}
                if !deck || (island,index)!=(4,14) || !matches!(lane,2|3) {return Ok(None);}
                let Some([a,b,c,f])=stock_dive_deck_face_pair(&group.faces) else{return Ok(None);};
                let gap=dive_deck_signed_gap;
                if start.y!=a.y+0.5
                    || !(0.008 .. 0.013).contains(&gap(c,a,start))
                    || !(-0.063 .. -0.057).contains(&gap(c,a,end))
                    || [(a,b),(b,c),(c,f),(f,a)].into_iter().any(|(p,q)|
                        gap(p,q,start).min(gap(p,q,end))<=0.102)
                {return Ok(None);}
                let axis=(c-a).as_dvec3();
                let offset=start.as_dvec3()-a.as_dvec3();
                let t=offset.dot(axis)/axis.length_squared();
                if !(0.5 .. 0.6).contains(&t) {return Ok(None);}
                let depth=offset-t*axis;
                let length=depth.length();
                let lane=depth*(32768./length);
                let normal: [f64;3]=lane.to_array();
                // Disallow ambiguous truncation. At these exact owner
                // inputs, each lane is >.2 away from a quantization
                // boundary and matches 5FDE8C through 5FDF30.
                if normal.iter().any(|x| (x-x.round()).abs()<0.15) {return Ok(None);}
                let row=GroundDualContactRow{
                    slot:0,normal_q15:normal.map(|v|v as i16),surface:0x17,
                    point_offset:(-depth).as_vec3().to_array(),signed_score:(0.5-length) as f32,
                };
                found=Some(row);
            }
        }
        Ok(Some(found))
    }

    /// Narrow clearance for the upward residual after the original
    /// rectangular Dive plate contact, after the live 914 lower hit.
    /// As the original center moves upwards no point on the known
    /// upward stock deck plane can come within the accepted native
    /// score. All other admitted nearby surfaces stay unresolved.
    #[allow(dead_code)]
    pub(crate) fn known_dive_plate_upward_retry_background(
        &self,sweep:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<bool> {
        use crate::uc1_player_graph::GroundCollisionMove;
        let from=Vec3::from_array(sweep.sphere_center);
        let move_by=Vec3::from_array(sweep.delta);
        let to=from+move_by;
        if sweep.probe!=GroundCollisionMove::WORLD_MOTION || move_by.y<=0.
            || !self.turn_wrappers_covered || !from.is_finite() || !to.is_finite()
            || from.abs().max_element()>=32. || to.abs().max_element()>=32.
            || self.primary_overlap(from,move_by,sweep.probe.radius+sweep.probe.tolerance)
        {return Ok(false);}
        let staged=sweep.probe.radius+TYPE_E_SPHERE_STAGE_PAD;
        let lo=from.min(to)-Vec3::splat(staged);
        let hi=from.max(to)+Vec3::splat(staged);
        let filter=FaceFilter::for_ground_probe(sweep.probe);
        for (_,_,group) in self.candidate_groups(from,move_by,staged)? {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if !filter.admits(face.native_surface) || !a.min(b).min(c).cmple(hi).all()
                    || !a.max(b).max(c).cmpge(lo).all() {continue;}
                let above=f64::from(from.y)-f64::from(a.y);
                if face.native_surface!=0x17 || face.native_flags!=0
                    || a.y!=0.650390625 || a.y!=b.y || a.y!=c.y
                    || above<=0.50125 || (b-a).cross(c-a).y<=0.
                {return Ok(false);}
            }
        }
        Ok(true)
    }

    fn flat_dual_motion_bound(&self,sweep:crate::uc1_player_graph::GroundCollisionWorldSweep,
        check_ordinary_score:bool)->Result<bool>
    {
        use crate::uc1_player_graph::GroundCollisionMove;
        let start=Vec3::from_array(sweep.sphere_center);
        let delta=Vec3::from_array(sweep.delta);
        let end=start+delta;
        if sweep.probe!=GroundCollisionMove::WORLD_MOTION || delta.y!=0.
            || delta==Vec3::ZERO || !self.turn_wrappers_covered
        {return Ok(false);}
        // Untyped primary adapters retain their independent exclusion;
        // the following bound covers only original Type-E triangles.
        if self.primary_overlap(start,delta,sweep.probe.radius+sweep.probe.tolerance) {
            return Ok(false);
        }
        // Include the wider Type-E geometric staging in both the group
        // enclosure and the edge-feature proof. +92=.999 merely limits
        // the search horizon; it is not a .001 expansion of this kernel.
        // This outward guard is not a physically enlarged sphere, a
        // selected contact, or a reconstruction of an adjusted endpoint.
        let radius=sweep.probe.radius+TYPE_E_SPHERE_STAGE_PAD;
        let lo=start.min(end)-Vec3::splat(radius);
        let hi=start.max(end)+Vec3::splat(radius);
        let filter=FaceFilter::for_ground_probe(sweep.probe);
        for (island,index,group) in self.candidate_groups(start,delta,radius)? {
            let original_edge_rejected=check_ordinary_score && (island,index)==(4,14)
                && stock_dive_fr_initial_edge_rejected(start,end,&group.faces);
            for (lane,face) in group.faces.iter().enumerate() {
                let [a,b,c]=face.vertices;
                if !filter.admits(face.native_surface) || !a.min(b).min(c).cmple(hi).all()
                    || !a.max(b).max(c).cmpge(lo).all() {continue;}
                if flat_interior_or_excluded(start,end,face.vertices,radius) {continue;}
                if original_edge_rejected && matches!(lane,2|3) {continue;}
                // Only the exact flat, upward, ordinary deck packet.
                // +.001 extra proof clearance is *not* a native
                // margin; it makes this geometric bound conservative
                // around the native reciprocal estimate / Q rounding.
                let score_bound=sweep.probe.radius + 0.002;
                if check_ordinary_score && start.abs().max_element()<32.
                    && end.abs().max_element()<32.
                    && a.abs().max(b.abs()).max(c.abs()).max_element()<32.
                    && face.native_surface==0x17 && face.native_flags==0
                {
                    let height=f64::from(start.y)-f64::from(a.y);
                    if a.y==0.650390625 && a.y==b.y && a.y==c.y
                        && (b-a).cross(c-a).y>0. && height>0.50125
                    {
                        // The prior original slide leaves a positive
                        // lift. For this exact stock horizontal deck
                        // plane, every interior, edge and vertex lies
                        // at least that far below both sphere centers.
                        // Even if .51 staging reports a row, its final
                        // .5 score is < -.001, with .00025 extra guard.
                        continue;
                    }
                    if (-1e-5 ..=0.002).contains(&(height-0.5))
                        && flat_interior_or_excluded(start,end,face.vertices,score_bound)
                    {continue;}
                }
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Analytic positive interior of one original flat primary-support
    /// plane. The outer None means unresolved, not a native miss. The
    /// caller must additionally exclude non-background registrations
    /// before publishing a PlayerCollision result.
    pub(crate) fn flat_type_e_support(&self, query:crate::uc1_player_graph::GroundCollisionSupportQuery)
        -> Result<Option<Option<FlatSupportReceipt>>>
    {
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let radius=query.probe.radius;
        if query.probe.query_word!=786 || query.probe.surface_filter()!=(0,0)
            || query.probe.tolerance!=0. || !((radius==0.05 && delta.y== -0.7)
                || (radius==0.1 && delta.y== -0.4))
            || delta.x!=0. || delta.z!=0.
        { return Ok(None); }
        // Default/unparsed background and an occupied unaudited wrapper
        // slot are unresolved even when no decoded triangles overlap.
        if !self.turn_wrappers_covered || self.primary_overlap(start,delta,radius) {
            return Ok(None);
        }
        let bounds_min=start.min(start+delta)-Vec3::splat(radius);
        let bounds_max=start.max(start+delta)+Vec3::splat(radius);
        let mut candidate=None::<(f32,u16)>;
        let mut confirmed=false;
        for (_,_,group) in self.candidate_groups(start,delta,radius)? {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if !a.min(b).min(c).cmple(bounds_max).all()
                    || !a.max(b).max(c).cmpge(bounds_min).all() {continue;}
                let Some(native_pat)=query.probe.type_e_candidate_pat(face.native_surface) else {continue;};
                let area=(b-a).cross(c-a);
                if area.length_squared()==0. {continue;}
                // Any other non-degenerate nearby face falls outside
                // this exact subset. In particular do not use a bound
                // center as a nearest point on a sloping triangle.
                if a.y!=b.y || a.y!=c.y || area.y<=0. {return Ok(None);}
                let plane=a.y;
                if candidate.is_some_and(|old|old!=(plane,native_pat)) {return Ok(None);}
                candidate=Some((plane,native_pat));
                let center_on_plane=start.with_y(plane);
                // Strictly inside one triangle: never admit a rim or
                // an ambiguous seam as an interior-only receipt.
                confirmed |= [(a,b),(b,c),(c,a)].into_iter()
                    .all(|(p,q)|(q-p).cross(center_on_plane-p).y>0.);
            }
        }
        let Some((plane,packet_pat))=candidate else {return Ok(Some(None));};
        let fraction=(start.y-radius-plane)/(-delta.y);
        if !confirmed || !(fraction>0. && fraction<1.) {return Ok(None);}
        Ok(Some(Some(FlatSupportReceipt {
            fraction,normal_q15:[0,i16::MAX,0],packet_pat,
        })))
    }

    /// The measured BCAS20024 A0 Type-E support seam can be reconstructed
    /// without a point-floor substitution. Query time, PAT, and Q15
    /// lanes are computed from installed geometry (not a stored reply).
    /// This is still only package-local: live body registration and
    /// actual ordered owner acceptance belong to the caller.
    #[cfg(test)]
    pub(crate) fn a0_east_primary_support_edge(&self, query:crate::uc1_player_graph::GroundCollisionSupportQuery)
        ->Result<Option<(f32,[i16;3],u16)>>
    {
        self.a0_east_primary_contact(query,(19,8),Some((19,2)),(1,0x1000))
    }

    /// Locally observed original A0 contact components in their installed
    /// Type-E groups. Two neighboring raw shared edges lead to two
    /// separate gravel interiors. No hand-authored floor heights or
    /// generic closest-point guess select among unverified features.
    pub(crate) fn a0_east_established_contact(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<(f32,[i16;3],u16)>> {
        let mut found=None;
        for (face,edge,tag) in [((19,8),None,(1,0x1000)),
            ((19,8),Some((19,2)),(1,0x1000)),((19,2),Some((19,1)),(1,0x1000)),
            ((1,5),None,(4,0)),((1,4),None,(4,0))]
        {
            if let Some(contact)=self.a0_east_primary_contact(query,face,edge,tag)? {
                if found.replace(contact).is_some(){return Ok(None);}
            }
        }
        Ok(found)
    }

    /// Original A0 lip's own PAT4 interior, not the earlier seam.
    /// The two stock primary forms use the same mounted face, but
    /// keep independent start/endpoint arithmetic and output times.
    pub(crate) fn a0_east_planted_primary_contact(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<(f32,[i16;3],u16)>> {
        self.a0_east_primary_contact(query,(43,14),None,(4,0))
    }

    /// Original warm Type-E worker is already clipped at zero by a
    /// known finite, facing rock overlap. A real same-material row
    /// then fails the existing +134 normal test; this is not a no-hit
    /// receipt and does not make the separate 786 body solve succeed.
    #[cfg(test)]
    pub(crate) fn a0_east_pool16_warm_zero_veto(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<bool>{
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let probe=query.probe;
        if !self.turn_wrappers_covered || !start.is_finite() || probe.query_word!=786
            || probe.surface_filter()!=(0,0) || probe.radius!=0.1 || probe.tolerance!=0.
            || delta!=Vec3::NEG_Y*0.4 || self.primary_overlap(start,delta,0.12)
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
        {return Ok(false);}
        let from=start.as_dvec3();
        let mut hit=false;
        for (i,j,group) in self.candidate_groups(start,Vec3::ZERO,0.11)?{
            for (k,face) in group.faces.iter().enumerate() {
                if sphere_prefix_strictly_separated(from,from,0.10003,face.vertices) {continue;}
                if i!=4 || !matches!((j,k),(43,9..=12)|(46,5|10..=12)|(47,1))
                    || (face.native_surface,face.native_flags)!=(3,0)
                {return Ok(false);}
                let Some((point,front,inside))=drop_nearest_at_start(from,face.vertices)
                else{return Ok(false);};
                let projected=from-point;
                let Some(axis)=projected.try_normalize()else{return Ok(false);};
                // This finite native cohort returns a face's original
                // winding normal or an edge's radial normal. Downward
                // directions cannot be selected by the 301120 dot.
                if axis.y>=0.398 || front.y>=0.398 {return Ok(false);}
                let signed=projected.dot(front);
                let authored_inner_back=matches!((j,k),(46,5)|(47,1)) && (-0.04.. -0.005).contains(&signed);
                // Mounted stock face 3197/3209 can emit its *authored
                // winding* on a shallow back overlap, unlike the
                // signed nearest edge axis. No generic backside rule.
                hit|=inside && (signed>0.001 || authored_inner_back)
                    && projected.length()<0.0999 && front.y>0.05;
            }
        }
        Ok(hit)
    }

    /// One initially overlapped finite PAT3 cold carrier; registered
    /// upper/other packets/roles remain a separate active proof.
    #[cfg(test)]
    pub(crate) fn a0_east_pool16_cold_initial_zero(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<(f32,[i16;3],u16)>>
    {
        let front=self.a0_east_pool16_cold_face_zero(query,(43,10))?;
        let shallow_back=self.a0_east_pool16_cold_face_zero(query,(46,5))?;
        Ok(match (front,shallow_back){(Some(v),None)|(None,Some(v))=>Some(v),_=>None})
    }

    #[cfg(test)]
    fn a0_east_pool16_cold_face_zero(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,lane:(usize,usize),
    )->Result<Option<(f32,[i16;3],u16)>>
    {
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        if !self.turn_wrappers_covered || !start.is_finite() || query.probe.query_word!=786
            || query.probe.surface_filter()!=(0,0) || query.probe.radius!=0.05
            || query.probe.tolerance!=0. || delta!=Vec3::NEG_Y*0.7
            || self.primary_overlap(start,delta,0.07)
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
        {return Ok(None);}
        let Some(face)=self.islands.get(4).and_then(|i|i.groups.get(lane.0)).and_then(|g|g.faces.get(lane.1))
            .filter(|f|(f.native_surface,f.native_flags)==(3,0))
        else{return Ok(None);};
        let from=start.as_dvec3();
        let Some((point,front,true))=drop_nearest_at_start(from,face.vertices)else{return Ok(None);};
        let signed=(from-point).dot(front);
        let authored=match lane{
            (43,10)=>(0.003..0.04995).contains(&signed) && (0.16..0.19).contains(&front.y),
            (46,5)=>(-0.02.. -0.012).contains(&signed) && (0.25..0.27).contains(&front.y),
            _=>false,
        };
        if !authored {return Ok(None);}
        for (i,j,group) in self.candidate_groups(start,Vec3::ZERO,0.07)? {
            for (k,other) in group.faces.iter().enumerate() {
                if (i,j,k)==(4,lane.0,lane.1) || query.probe.type_e_candidate_pat(other.native_surface).is_none()
                    || sphere_prefix_strictly_separated(from,from,signed.abs()+0.00012,other.vertices)
                {continue;}
                return Ok(None);
            }
        }
        let n=front.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16);
        Ok(Some((0.,n,3)))
    }

    #[cfg(test)]
    pub(crate) fn a0_east_pool16_rock_primary_contact(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<(f32,[i16;3],u16)>> {
        let candidates=[(43,11),(43,9),(43,10)];
        let mut accepted=None;
        for lane in candidates{
            if let Some(hit)=self.a0_east_primary_contact(query,lane,None,(3,0))? {
                if accepted.replace(hit).is_some(){return Ok(None);}
            }
        }
        Ok(accepted)
    }

    fn a0_east_primary_contact(&self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
        lane:(usize,usize),neighbor:Option<(usize,usize)>,tag:(u16,u16))
        ->Result<Option<(f32,[i16;3],u16)>>
    {
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let radius=query.probe.radius;
        if query.probe.query_word!=786 || query.probe.surface_filter()!=(0,0)
            || query.probe.tolerance!=0.
            || !(radius==0.1 && delta==Vec3::new(0.,-0.4,0.)
                || matches!((lane,tag),((43,14),(4,0))|((43,9|10|11),(3,0)))
                    && neighbor.is_none() && radius==0.05 && delta==Vec3::new(0.,-0.7,0.))
            || !start.is_finite() || !self.turn_wrappers_covered
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=5752
            || self.primary_overlap(start,delta,radius+TYPE_E_SPHERE_STAGE_PAD)
        {return Ok(None);}
        let Some(island)=self.islands.get(4).filter(|i|i.groups.len()==69) else {return Ok(None);};
        let at=|(g,l):(usize,usize)|island.groups.get(g)?.faces.get(l)
            .filter(|f|(f.native_surface,f.native_flags)==tag);
        let Some(first)=at(lane) else {return Ok(None);};
        let (from,by)=(start.as_dvec3(),delta.as_dvec3());
        let r=f64::from(radius);
        let (t,normal)=if let Some(other)=neighbor {
            let Some(second)=at(other) else{return Ok(None);};
            let Some(hit)=shared_primary_edge(from,by,r,[first.vertices,second.vertices])
                else {return Ok(None);};
            hit
        }else{
            // Require the contact footprint strictly inside its
            // original finite triangle before its Q15 receipt.
            let [a,b,c]=first.vertices.map(|v|v.as_dvec3());
            let Some(n)=(b-a).cross(c-a).try_normalize() else{return Ok(None);};
            let denom=-n.dot(by);
            let authored_low_rock=matches!(lane,(43,9|10|11)) && tag==(3,0) && (0.15..0.30).contains(&n.y);
            if !(authored_low_rock || n.y>0.405) || denom<=0. {return Ok(None);}
            let t=((from-a).dot(n)-r)/denom;
            let point=from+by*t-r*n;
            if !(0. ..1.).contains(&t) || ![(a,b),(b,c),(c,a)].into_iter().all(|(a,b)|{
                (b-a).cross(point-a).dot(n)>0.00001
            }) {return Ok(None);}
            (t,n)
        };
        // A small positive proof guard doesn't reach the next admitted
        // feature. Never resolve a coplanar/earlier contact by indexing.
        let finish=from+by*(t+0.001).min(1.);
        let margin=radius+TYPE_E_SPHERE_STAGE_PAD;
        let lo=start.min(finish.as_vec3())-Vec3::splat(margin);
        let hi=start.max(finish.as_vec3())+Vec3::splat(margin);
        for (i,j,g) in self.candidate_groups(start,finish.as_vec3()-start,margin)? {
            for (k,f) in g.faces.iter().enumerate() {
                let [a,b,c]=f.vertices;
                if i==4 && ((j,k)==lane || neighbor==Some((j,k))) {continue;}
                if query.probe.type_e_candidate_pat(f.native_surface).is_none()
                    || !a.min(b).min(c).cmple(hi).all() || !a.max(b).max(c).cmpge(lo).all()
                {continue;}
                if !sphere_prefix_strictly_separated(from,finish,r+0.0005,f.vertices) {
                    return Ok(None);
                }
            }
        }
        let q=normal.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16);
        Ok(Some((t as f32,q,first.native_surface)))
    }

    /// Only one decoded/staged background wrapper. The caller must
    /// census every contemporaneous registration including UDS owners.
    #[allow(dead_code)]
    pub(crate) fn is_clear_of_established_primary_prefix(&self,
        query:crate::uc1_player_graph::GroundCollisionSupportQuery, fraction:f32)->Result<bool>
    {
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let radius=query.probe.radius;
        if !self.turn_wrappers_covered || query.probe.query_word!=786
            || query.probe.surface_filter()!=(0,0) || query.probe.tolerance!=0.
            || !(radius==0.1 && delta==Vec3::new(0.,-0.4,0.)
                || radius==0.05 && delta==Vec3::new(0.,-0.7,0.))
            || !start.is_finite() || !(0. ..=1.).contains(&fraction)
        {return Ok(false);}
        let travel=delta*(fraction+0.001).min(1.);
        let end=start+travel;
        let envelope=radius+TYPE_E_SPHERE_STAGE_PAD;
        if self.primary_overlap(start,travel,envelope) {return Ok(false);}
        let lo=start.min(end)-Vec3::splat(envelope);
        let hi=start.max(end)+Vec3::splat(envelope);
        for (_,_,group) in self.candidate_groups(start,travel,envelope)? {
            for face in &group.faces {
                let [a,b,c]=face.vertices;
                if query.probe.type_e_candidate_pat(face.native_surface).is_none()
                    || !a.min(b).min(c).cmple(hi).all() || !a.max(b).max(c).cmpge(lo).all()
                {continue;}
                if !sphere_prefix_strictly_separated(start.as_dvec3(),end.as_dvec3(),
                    f64::from(radius)+0.0005,face.vertices)
                {return Ok(false);}
            }
        }
        Ok(true)
    }

    /// Nearest admitted front face from these registered background
    /// shapes. A primary bounds overlap cannot mean a miss if its
    /// type-5 Water triangle stream did not validate.
    pub(crate) fn aim_ray_background(&self, from: Vec3, delta: Vec3) -> Result<Option<f32>> {
        Ok(self.aim_ray_background_face(from,delta)?.map(|(fraction,_)|fraction))
    }

    /// Return the original distinction needed by the instant projectile
    /// update: Water (code 1) is not ordinary scenery (code 3).
    pub(crate) fn aim_ray_background_face(&self, from: Vec3, delta: Vec3) -> Result<Option<(f32,bool)>> {
        let mut best = self.aim_ray_water(from, delta)?.map(|fraction|(fraction,true));
        for (_, _, group) in self.candidate_groups(from, delta, 0.)? {
            for face in &group.faces {
                if FaceFilter::AIM_RAY.admits(face.native_surface)
                    && let Some(t) = crate::ground::uc1_front_ray_triangle(from, delta, face.vertices)
                    && best.is_none_or(|old| t < old.0)
                { best = Some((t,false)); }
            }
        }
        Ok(best)
    }

    pub(crate) fn aim_ray_water(&self, from: Vec3, delta: Vec3) -> Result<Option<f32>> {
        ensure!(from.is_finite() && delta.is_finite() && (from + delta).is_finite(),
            "invalid UC1 primary Water segment");
        let mut best = None::<f32>;
        let lo = from.min(from + delta);
        let hi = from.max(from + delta);
        for part in self.primary.iter().filter(|part|part.minimum.cmple(hi).all() && part.maximum.cmpge(lo).all()) {
            use anyhow::Context;
            // All accepted water faces carry only raw 0x4000, which
            // intersects no 0x0200 rejected surface bits above.
            for &triangle in part.water.as_ref().context("untranslated UC1 primary Water ray")? {
                if let Some(t)=crate::ground::uc1_front_ray_triangle(from, delta, triangle)
                    && best.is_none_or(|old|t<old)
                { best=Some(t); }
            }
        }
        Ok(best)
    }

    /// A floor receipt from these authored background faces only. Native
    /// 301500 reports a projected sphere hit, so preserve the fraction
    /// rather than replacing it with a rendered-mesh height.
    pub(crate) fn sphere_cast_background(
        &self,
        from: Vec3,
        delta: Vec3,
        radius: f32,
        filter: FaceFilter,
    ) -> Result<Option<f32>> {
        let mut best = None::<f32>;
        for (_, _, group) in self.candidate_groups(from, delta, radius)? {
            for face in &group.faces {
                if !filter.admits(face.native_surface) {
                    continue;
                }
                let [a, b, c] = face.vertices;
                if (b - a).cross(c - a).length_squared() == 0. {
                    continue;
                }
                if let Some((t, normal)) = crysirror_physics::sweep_ball_triangle_projected(
                    from,
                    delta,
                    radius,
                    face.vertices,
                    best.unwrap_or(1.),
                    crysirror_physics::SweepRefinement {
                        // Host closest-point solver convergence, not
                        // the retail query's larger authored inflation.
                        contact_distance: 1e-5,
                        min_closing: 0.,
                        max_iterations: 24,
                    },
                ) && normal.dot(delta) < 0.
                    && best.is_none_or(|x| t < x)
                {
                    best = Some(t);
                }
            }
        }
        Ok(best)
    }
}

#[cfg(test)]
#[test]
fn separately_masked_stock_face_word_is_not_shape_side_data() -> Result<()> {
    let mut bg = Background {
        turn_wrappers_covered: false,
        primary: vec![],
        islands: vec![Island {
            groups: vec![FaceGroup {
                minimum: Vec3::new(-2., 0., -2.),
                maximum: Vec3::new(2., 0., 2.),
                faces: vec![Face {
                    vertices: [
                        Vec3::new(-2., 0., -2.),
                        Vec3::new(0., 0., 2.),
                        Vec3::new(2., 0., -2.),
                    ],
                    native_surface: 0x0017,
                    native_flags: 0x2000,
                }],
            }],
        }],
    };
    let cast =
        |bg: &Background, filter| bg.sphere_cast_background(Vec3::Y, -Vec3::Y * 2., 0.2, filter);
    assert!((cast(&bg, FaceFilter::CAMERA)?.unwrap() - 0.4).abs() < 2e-5);
    let face = &mut bg.islands[0].groups[0].faces[0];
    assert_eq!(face.native_flags, 0x2000);
    face.native_surface |= 0x2000;
    assert!(cast(&bg, FaceFilter::CAMERA)?.is_none());
    assert!(cast(&bg, FaceFilter::FLOOR)?.is_some());
    Ok(())
}

#[cfg(test)]
#[test]
fn stock_flat_dual_motion_never_discards_a_seam_or_unresolved_registration() -> Result<()> {
    use crate::uc1_player_graph::{GroundCollisionMove, GroundCollisionWorldSweep};
    let mut bg=Background{
        turn_wrappers_covered:true,primary:vec![],islands:vec![Island{
            groups:vec![FaceGroup{
                minimum:Vec3::new(-3.,0.,-3.),maximum:Vec3::new(3.,0.,3.),
                faces:vec![Face{vertices:[
                    Vec3::new(-3.,0.,-3.),Vec3::new(0.,0.,3.),Vec3::new(3.,0.,-3.),
                ],native_surface:0x17,native_flags:0x400}],
            }],
        }],
    };
    let inside=GroundCollisionWorldSweep{
        probe:GroundCollisionMove::WORLD_MOTION,sphere_center:[0.,0.46,0.],
        delta:[0.05,0.,0.],
    };
    assert!(bg.known_background_nonblocking_for_flat_dual_motion(inside)?);
    let across=GroundCollisionWorldSweep{sphere_center:[1.36,0.46,0.],delta:[0.28,0.,0.],..inside};
    assert!(!bg.known_background_nonblocking_for_flat_dual_motion(across)?,
        "a pure horizontal request can meet the original triangle edge");
    let outside=GroundCollisionWorldSweep{sphere_center:[1.84,0.46,0.],..inside};
    assert!(bg.known_background_nonblocking_for_flat_dual_motion(outside)?);
    // A 5 cm near-rim sweep at EXACT native radius height excludes
    // the face under the obsolete .501 disk but not the .510 Type-E
    // geometric enclosure. Return unresolved, not a claimed edge hit.
    let near_staged_edge=GroundCollisionWorldSweep{
        sphere_center:[0.,0.5,-3.05],delta:[0.02,0.,0.],..inside
    };
    assert!(flat_interior_or_excluded(near_staged_edge.sphere_center.into(),
        Vec3::from_array(near_staged_edge.sphere_center)+Vec3::from_array(near_staged_edge.delta),
        bg.islands[0].groups[0].faces[0].vertices,inside.probe.radius+inside.probe.tolerance));
    assert!(!bg.known_background_nonblocking_for_flat_dual_motion(near_staged_edge)?);
    assert!(!bg.known_background_nonblocking_for_flat_dual_motion(
        GroundCollisionWorldSweep{delta:[0.05,-0.01,0.],..inside})?);
    assert!(!Background::default().known_background_nonblocking_for_flat_dual_motion(inside)?);
    let face=&mut bg.islands[0].groups[0].faces[0];
    face.native_surface=0x0417;
    assert!(bg.known_background_nonblocking_for_flat_dual_motion(across)?,
        "only the original packet PAT masks a possible edge, never the separate side flags");
    Ok(())
}

impl Background {
    fn a1_crest_original_island(&self)->Option<&Island>{
        if !self.turn_wrappers_covered || self.islands.len()!=56
            || self.islands.iter().flat_map(|i|&i.groups).map(|g|g.faces.len()).sum::<usize>()!=31344
        {return None;}
        // The earlier authored wet wrapper contributes two islands.
        self.islands.get(43).filter(|i|i.groups.len()==19
            && i.groups.iter().map(|g|g.faces.len()).sum::<usize>()==288)
    }
    fn a1_crest_primaries_clear(&self,s:Vec3,d:Vec3,r:f32)->bool{
        let (lo,hi)=(s.min(s+d)-Vec3::splat(r),s.max(s+d)+Vec3::splat(r));
        let (from,to)=(s.as_dvec3(),(s+d).as_dvec3());
        self.primary.iter().map(|p|p.water.as_ref().map(|w|w.len()))
            .eq([Some(838),Some(360),Some(174)])
            && self.primary.iter().all(|part|part.water.as_ref().is_some_and(|water|
                water.iter().all(|&vertices|{
                    let [a,b,c]=vertices;
                    !a.min(b).min(c).cmple(hi).all() || !a.max(b).max(c).cmpge(lo).all()
                        || sphere_prefix_strictly_separated(from,to,f64::from(r),vertices)
                })))
    }
    pub(crate) fn a1_crest_empty_companion_background(&self)->bool {
        self.turn_wrappers_covered && self.islands.is_empty() && self.primary.is_empty()
    }
}

fn jungle_vine_4018_shape_axis_clear(from:glam::DVec3,to:glam::DVec3,
    radius:f64, tri:[Vec3;3])->bool
{
    let points=tri.map(|v|v.as_dvec3());
    let [a,b,c]=points;
    let m=to-from;
    let m2=m.length_squared();
    if !m2.is_finite() || m2<=1e-12 {return false;}
    let proves_clear=|axis:glam::DVec3| axis.try_normalize().is_some_and(|axis|
        points.into_iter().all(|p|(from-p).dot(axis).min((to-p).dot(axis))>radius));
    let n=(b-a).cross(c-a);
    if proves_clear(n) || proves_clear(-n) {return true;}
    let on=|p:glam::DVec3,origin:glam::DVec3,delta:glam::DVec3,d2:f64| {
        origin + delta*((p-origin).dot(delta)/d2).clamp(0.,1.)
    };
    for (p,q) in [(a,b),(b,c),(c,a)] {
        if proves_clear(on(p,from,m,m2)-p) {return true;}
        let edge=q-p;
        let e2=edge.length_squared();
        if e2<=1e-12 {continue;}
        if proves_clear(from-on(from,p,edge,e2)) || proves_clear(to-on(to,p,edge,e2)){
            return true;
        }
        let w=from-p;
        let (me,mw,ew)=(m.dot(edge),m.dot(w),edge.dot(w));
        let det=m2*e2-me*me;
        if det<=1e-12 {continue;}
        let (t,u)=((me*ew-e2*mw)/det,(m2*ew-me*mw)/det);
        if (0.0..=1.).contains(&t) && (0.0..=1.).contains(&u)
            && proves_clear(w+t*m-u*edge) {return true;}
    }
    false
}

fn a1_vine_vertical_feature_vote(
    center:glam::DVec3,delta:glam::DVec3,a:glam::DVec3,b:glam::DVec3,
)->Option<bool> {
    let edge=b-a;
    let l2=edge.length_squared();
    let w=center-a;
    let (param,param_step)=if l2<1e-14 {(0.,0.)}else{(w.dot(edge)/l2,delta.dot(edge)/l2)};
    let r=w-param*edge;
    let m=delta-param_step*edge;
    let aa=m.length_squared();
    let bb=r.dot(m);
    let roots=|radius:f64|->Option<(f64,f64)> {
        let cc=r.length_squared()-radius*radius;
        let discriminant=bb*bb-aa*cc;
        (aa>1e-12 && discriminant>=0.).then(|| {
            let q=discriminant.sqrt();
            ((-bb-q)/aa,(-bb+q)/aa)
        })
    };
    let Some((begin,end))=roots(0.1001)else{return Some(false);};
    if end<0. || begin>1. {return Some(false);}
    let (t0,t1)=(begin.max(0.),end.min(1.));
    let (u0,u1)=(param+param_step*t0,param+param_step*t1);
    if u0.max(u1)< -2e-5 || u0.min(u1)>1.+2e-5 {return Some(false);}
    if begin<=0. {
        // Starting inside an infinite edge tube but outside the finite
        // projection can first reach a *vertex*, not re-enter the tube.
        return (!( -2e-5..=1.+2e-5).contains(&param)).then_some(false);
    }
    let (inner,_)=roots(0.0999)?;
    if inner>1. || inner<begin {return None;}
    let (u_begin,u_inner)=(param+param_step*begin,param+param_step*inner);
    if u_begin.max(u_inner)< -2e-5 || u_begin.min(u_inner)>1.+2e-5 {
        return Some(false);
    }
    // Actual contact uses the entry root. Bound its *smallest* upward
    // component throughout the possible native radius and Q15 rounding.
    let up0=(r+m*begin).y;
    let up1=(r+m*inner).y;
    (up0.min(up1)>0.1001*0.405+0.000003).then_some(true)
}

#[derive(Debug,PartialEq,Eq)]
pub(crate) struct A1UpperSupportVote {
    pub(crate) restrict_fast_mix:bool,
    pub(crate) supported:bool,
}


impl Background {
    pub(crate) fn a1_cold_primary_support_vote(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<A1UpperSupportVote>> {
        let s=Vec3::from_array(query.origin);
        let d=Vec3::from_array(query.delta);
        let q=query.probe;
        if self.a1_crest_original_island().is_none() || !s.is_finite()
            || q.query_word!=786 || q.surface_filter()!=(0,0)
            || q.radius!=0.1 || q.tolerance!=0. || d!=Vec3::NEG_Y*0.4
            || !(26.47..27.94).contains(&s.x) || !(10.99..11.40).contains(&s.z)
            || !(13.68..13.73).contains(&s.y) || !self.a1_crest_primaries_clear(s,d,0.112)
        {return Ok(None);}
        let Some(island)=self.islands.get(45).filter(|i|i.groups.len()==63
            && i.groups.iter().map(|g|g.faces.len()).sum::<usize>()==984)
        else{return Ok(None);};
        let (from,by)=(s.as_dvec3(),d.as_dvec3());
        let end=from+by;
        let mut guaranteed_positive=false;
        for (i,g,list) in self.candidate_groups(s,d,0.112)? {
            for (k,face) in list.faces.iter().enumerate() {
                if jungle_vine_4018_shape_axis_clear(from,end,0.1001,face.vertices) {
                    continue;
                }
                // Reject any differently configured or unclassified raw
                // participant (including PAT bit7/bit12) before considering
                // the robust upper-ridge manifold.
                if i!=45 || g!=3 || !matches!(k,3|4|9|12|13)
                    || (face.native_surface,face.native_flags)!=(3,0)
                {return Ok(None);}
                let [a,b,c]=face.vertices.map(|p|p.as_dvec3());
                let Some(n)=(b-a).cross(c-a).try_normalize()else{return Ok(None);};
                let height=(from-a).dot(n);
                let step=by.dot(n);
                let sides=[(a,b),(b,c),(c,a)];
                let floor_projected=from-height*n;
                let projected_step=by-step*n;
                // Both the signed plane band and all projected edge
                // halfspaces are affine in t. An overlapping collider's
                // infinite side plane isn't a finite guaranteed feature.
                let mut plane_lo=0f64;
                let mut plane_hi=1f64;
                let mut bound=|value:f64,drift:f64| {
                    if drift>1e-12 {plane_lo=plane_lo.max(-value/drift);}
                    else if drift< -1e-12 {plane_hi=plane_hi.min(-value/drift);}
                    else if value<0. {plane_lo=1.;plane_hi=0.;}
                };
                bound(height+0.1001,step);
                bound(0.1001-height,-step);
                for (u,v) in sides {
                    let e=v-u;
                    bound(e.cross(floor_projected-u).dot(n)+0.00001,e.cross(projected_step).dot(n));
                }
                // The ordinary front-plane candidate starts in front
                // and approaches the face. A center already behind an
                // infinite side plane and leaving it cannot enter its
                // finite *face* later. Its finite edges are still tested.
                let already_behind_and_departing=height< -0.001 && step< -1e-7 && plane_lo>1e-5;
                // If the sphere stays within the infinite plane slab
                // throughout, reaching the finite polygon from outside
                // is also an edge/vertex entry, not a plane crossing.
                let confined_to_slab=plane_lo>1e-5 && height.abs()<0.0998
                    && (height+step).abs()<0.0998;
                if plane_lo<=plane_hi && !already_behind_and_departing && !confined_to_slab
                    && (n.y<=0.405 || height<=0.1001)
                {
                    return Ok(None);
                }
                if n.y>0.405 && height>0.1001 {
                    let t=(height-0.1)/-step;
                    let foot=from+by*t-0.1*n;
                    let strictly_interior=sides.into_iter().all(|(a,b)|
                        (b-a).cross(foot-a).dot(n)>0.000015);
                    if strictly_interior && (0.001..0.999).contains(&t) {
                        if island.groups.get(g).and_then(|group|group.faces.get(k)).is_none() {
                            return Ok(None);
                        }
                        guaranteed_positive=true;
                    }
                }
                for (p,q) in sides.into_iter().chain([(a,a),(b,b),(c,c)]) {
                    match a1_vine_vertical_feature_vote(from,by,p,q) {
                        None=>return Ok(None),
                        Some(true)=>guaranteed_positive=true,
                        Some(false)=>{},
                    }
                }
            }
        }
        // Return the two unanimous values, not a selected normal or
        // transform. The interior witness is not necessarily the winner.
        Ok(guaranteed_positive.then_some(A1UpperSupportVote {
            restrict_fast_mix:false, supported:true,
        }))
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct A1ColdSharedEdge {
    pub(crate) clip_distance:f32,
    pub(crate) world_contact:[f32;3],
    pub(crate) normal_q15:[i16;3],
}


impl Background {
    pub(crate) fn a1_cold_shared_lower_edge(
        &self,q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<A1ColdSharedEdge>> {
        let from=Vec3::from_array(q.sphere_center);
        let d=Vec3::from_array(q.delta);
        let actual=(from+d)-from;
        let to=(from+d).as_dvec3();
        let s=from.as_dvec3();
        let Some(prepared)=crate::uc1_player_graph::GroundOrdinaryPrepared914::world(q.sphere_center,q.delta)
            else{return Ok(None);};
        if self.a1_crest_original_island().is_none()
            || q.probe.query_word!=914 || q.probe.surface_filter()!=(0x400,0)
            || q.probe.radius!=0.5 || q.probe.tolerance!=0.001
            || !(27.90..27.94).contains(&from.x) || !(13.83..13.87).contains(&from.y)
            || !(11.0..11.04).contains(&from.z)
            || !(0.002..0.012).contains(&d.x) || !(-0.008.. -0.0002).contains(&d.z)
            || d.y!=0. || !self.a1_crest_primaries_clear(from,d,0.512)
        {return Ok(None);}
        let Some(island)=self.islands.get(45).filter(|v|
            v.groups.len()==63 && v.groups.iter().map(|g|g.faces.len()).sum::<usize>()==984)
        else{return Ok(None);};
        let Some(group)=island.groups.get(3) else{return Ok(None);};
        let Some((first,second))=group.faces.get(12).zip(group.faces.get(13))
            .filter(|(a,b)|a.native_surface==3 && b.native_surface==3)
        else{return Ok(None);};
        let [a,b,c]=first.vertices.map(|v|v.as_dvec3());
        let [d0,d1,d2]=second.vertices.map(|v|v.as_dvec3());
        if d0!=a || d1!=c || a==c || ![a,b,c,d2].into_iter().all(|v|v.is_finite()) {
            return Ok(None);
        }
        for (p0,p1,p2) in [(c,a,b),(a,c,d2)] {
            let e=p1-p0;
            let Some(n)=e.cross(p2-p0).try_normalize() else{return Ok(None);};
            // Both oriented center projections remain on the outside
            // of these winding edges. This cannot be a face-interior
            // contact or a misidentified angular side.
            if n.y<0.9 || [s,to].into_iter().any(|x|
                (x-p0).dot(n)<=0. || e.cross(x-p0).dot(n)>= -0.00001)
            {return Ok(None);}
        }
        let e=c-a;
        let e2=e.length_squared();
        let axis=glam::DVec3::from_array(prepared.unit.map(f64::from));
        let along=((s-a).dot(e)/e2,axis.dot(e)/e2);
        let q0=s-a-along.0*e;
        let v=axis-along.1*e;
        let vv=v.length_squared();
        let qp=q0.dot(v);
        let qq=q0.length_squared()-0.25;
        let disc=qp*qp-vv*qq;
        if vv<=0. || qp>=0. || qq<=0. || disc<=0. {return Ok(None);}
        let distance=qq/(-qp+disc.sqrt());
        let qfoot=along.0+along.1*distance;
        if !(0.001..0.999).contains(&qfoot) || !(0.00002..f64::from(prepared.distance)).contains(&distance) {
            return Ok(None);
        }
        let n=(q0+v*distance)*2.;
        let normal_q15=n.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.)as i16);
        if n.y<=0.9 || normal_q15.into_iter().map(f64::from).zip(axis.to_array())
            .map(|(a,b)|a*b).sum::<f64>() >= -0.01
        {return Ok(None);}
        for (i,g,list) in self.candidate_groups(from,actual,0.512)? {
            for (f,t) in list.faces.iter().enumerate() {
                if matches!((i,g,f),(45,3,12..=13)) || q.probe.type_e_candidate_pat(t.native_surface).is_none() {continue;}
                if !jungle_vine_4018_shape_axis_clear(s,to,0.50003,t.vertices) {return Ok(None);}
            }
        }
        Ok(Some(A1ColdSharedEdge{clip_distance:distance as f32,world_contact:(a+e*qfoot).as_vec3().to_array(),normal_q15}))
    }
}

impl Background {
    /// Conservative *post-reducer* miss for the BCAS20024 cold ridge.
    /// Native type E searches padded .51; negative unpadded score can
    /// emit a candidate. Only real separation at that padded radius,
    /// or the known two finite edge rows with a proven non-opposing
    /// end-clamped normal, may be treated as a 3019A0 miss.
    pub(crate) fn a1_cold_world_score_definitely_misses(
        &self,q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<bool>> {
        let from=Vec3::from_array(q.sphere_center);
        let by=Vec3::from_array(q.delta);
        let to=from+by;
        if self.a1_crest_original_island().is_none()
            || q.probe.query_word!=914 || q.probe.surface_filter()!=(0x400,0)
            || q.probe.radius!=0.5 || q.probe.tolerance!=0.001
            || !from.is_finite() || !by.is_finite() || by.length()>0.03
            || !(27.85..27.95).contains(&from.x) || !(11.0..11.05).contains(&from.z)
            || !((13.83..13.87).contains(&from.y)||(14.58..14.62).contains(&from.y))
            || !self.a1_crest_primaries_clear(from,by,0.512)
        {return Ok(None);}
        let (s,t)=(from.as_dvec3(),to.as_dvec3());
        let mut shared=false;
        for (i,g,group) in self.candidate_groups(from,to-from,0.512)? {
            for (f,face) in group.faces.iter().enumerate() {
                if q.probe.type_e_candidate_pat(face.native_surface).is_none()
                    || jungle_vine_4018_shape_axis_clear(s,t,0.51003,face.vertices)
                {continue;}
                if !matches!((i,g,f),(45,3,12..=13)) || (face.native_surface,face.native_flags)!=(3,0) {
                    return Ok(None);
                }
                shared=true;
            }
        }
        if !shared{return Ok(Some(true));}
        let Some(group)=self.islands.get(45).and_then(|i|i.groups.get(3)) else{return Ok(None);};
        let Some((first,second))=group.faces.get(12).zip(group.faces.get(13))
            .filter(|(a,b)|(a.native_surface,a.native_flags)==(3,0) && (b.native_surface,b.native_flags)==(3,0))
        else{return Ok(None);};
        let [a,b,c]=first.vertices.map(|v|v.as_dvec3());
        let [a0,c0,d]=second.vertices.map(|v|v.as_dvec3());
        if a!=a0 || c!=c0 || a==c {return Ok(None);}
        for (p0,p1,p2) in [(c,a,b),(a,c,d)] {
            let edge=p1-p0;
            let Some(up)=edge.cross(p2-p0).try_normalize() else{return Ok(None);};
            if up.y<=0.9 || [s,t].into_iter().any(|x|
                (x-p0).dot(up)<=0. || edge.cross(x-p0).dot(up)>=-0.00001)
            {return Ok(None);}
        }
        let edge=c-a; let l2=edge.length_squared();
        let ray=|x:glam::DVec3|{
            let f=(x-a).dot(edge)/l2;
            (0.001..0.999).contains(&f).then_some(x-a-edge*f)
        };
        let Some((p,e))=ray(s).zip(ray(t)) else{return Ok(None);};
        let r=e-p;
        let d2=r.length_squared();
        if d2<=1e-18 {return Ok(None);}
        let nearest=p+r*(-p.dot(r)/d2).clamp(0.,1.);
        // Whole interval lies in the same padded tube but entirely
        // outside the actual surface sphere. The original negative
        // score row then keeps the existing endpoint clip W; its Q15
        // direction is formed from the separately rounded end.
        if nearest.length()<=0.50003
            || p.length().max(e.length())>=0.5098
        {return Ok(Some(false));}
        let n=e.normalize();
        let request=by.as_dvec3();
        let dot=n.dot(request);
        // The original Q15 normal is rounded independently per lane.
        // Bound that conversion plus VMX reciprocal sqrt error and
        // require a strict positive margin; near-zero is not a miss.
        let err=request.abs().element_sum()*(4./32768.)+2e-8;
        Ok(Some(dot>err))
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct A1ColdTerminalEdge {
    pub(crate) normal_q15:[i16;3],
    pub(crate) f:f32,
}
impl Background {
    /// Verified cold adjacent entry only: original .51 padded search
    /// found the same finite seam, but it remains outside .5 throughout
    /// this packet. Here the original job leaves W == prepared length
    /// and emits a negative unpadded score; that is not a world miss.
    pub(crate) fn a1_cold_terminal_edge(
        &self,q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<A1ColdTerminalEdge>> {
        let from=Vec3::from_array(q.sphere_center);
        let raw=Vec3::from_array(q.delta);
        let to=from+raw;
        let actual=to-from;
        if self.a1_crest_original_island().is_none() || q.probe.query_word!=914
            || q.probe.surface_filter()!=(0x400,0) || q.probe.radius!=0.5 || q.probe.tolerance!=0.001
            || !(27.90..27.94).contains(&from.x) || !(11.0..11.04).contains(&from.z)
            || !(13.83..13.87).contains(&from.y) || raw.y!=0.
            || !(0.0003..0.003).contains(&raw.length())
            || !self.a1_crest_primaries_clear(from,actual,0.512)
        {return Ok(None);}
        let Some(island)=self.islands.get(45).filter(|v|
            v.groups.len()==63 && v.groups.iter().map(|g|g.faces.len()).sum::<usize>()==984)
        else{return Ok(None);};
        let Some(group)=island.groups.get(3) else{return Ok(None);};
        let Some((first,second))=group.faces.get(12).zip(group.faces.get(13))
            .filter(|(a,b)|(a.native_surface,a.native_flags)==(3,0) && (b.native_surface,b.native_flags)==(3,0))
        else{return Ok(None);};
        let [a,b,c]=first.vertices.map(|v|v.as_dvec3());
        let [d0,d1,d2]=second.vertices.map(|v|v.as_dvec3());
        if d0!=a || d1!=c || a==c {return Ok(None);}
        let [s,t]=[from,to].map(|v|v.as_dvec3());
        for (p0,p1,p2) in [(c,a,b),(a,c,d2)] {
            let e=p1-p0;
            let Some(n)=e.cross(p2-p0).try_normalize()else{return Ok(None);};
            if n.y<=0.9 || [s,t].into_iter().any(|x|
                (x-p0).dot(n)<=0. || e.cross(x-p0).dot(n)>=-0.00001)
            {return Ok(None);}
        }
        let e=c-a; let e2=e.length_squared();
        let r=|x:glam::DVec3|{
            let f=(x-a).dot(e)/e2;
            (0.001..0.999).contains(&f).then_some(x-a-e*f)
        };
        let Some((r0,r1))=r(s).zip(r(t)) else{return Ok(None);};
        let d=r1-r0; let len=r1.length();
        if !(0.50005..0.5015).contains(&len) || r1.dot(d)>=-0.00000001 {return Ok(None);}
        let n=r1/len;
        if n.y<=0.9 {return Ok(None);}
        let normal_q15=n.to_array().map(|v|(v*32768.).trunc().clamp(-32768.,32767.) as i16);
        let k=glam::Vec3::from_array(normal_q15.map(|v|f32::from(v)/32768.));
        if k.dot(raw)>=-0.000001 {return Ok(None);}
        for (i,g,list) in self.candidate_groups(from,actual,0.512)? {
            for (f,o) in list.faces.iter().enumerate() {
                if matches!((i,g,f),(45,3,12..=13)) || q.probe.type_e_candidate_pat(o.native_surface).is_none() {continue;}
                // The known pair's score is >=−.0015. A participant
                // outside .5021 cannot win; refuse every ambiguity.
                if !jungle_vine_4018_shape_axis_clear(s,t,0.5021,o.vertices) {return Ok(None);}
            }
        }
        // 301C48..301D50 compares the separately rounded prepared
        // endpoint to the original request length. f can exceed one.
        let magnitude=|q:Vec3|{
            let d=q.as_dvec3();d.dot(d).sqrt()
        };
        let f=(magnitude(actual)/magnitude(raw)) as f32;
        Ok(f.is_finite().then_some(A1ColdTerminalEdge{normal_q15,f}))
    }
}

// A convex feature's squared distance along a linear request is convex.
// If its nonzero starting separation rises, every later nearest-point
// vector is likewise non-opposing. Use a large signed guard before
// the native Q15 conversion and keep uncertain geometry unclassified.
fn a1_crest_convex_feature_clear(
    from:glam::DVec3, to:glam::DVec3, a:glam::DVec3,b:glam::DVec3,
    expanded:f64, q15_guard:f64,
)->bool {
    let closest=|v:glam::DVec3| {
        let axis=b-a;
        let den=axis.length_squared();
        if den<=1e-14 {a} else {a+axis*((v-a).dot(axis)/den).clamp(0.,1.)}
    };
    let initial=from-closest(from);
    let final_axis=to-closest(to);
    // Separating plane for both endpoints bypasses an irrelevant edge
    // or vertex (including some whose directional sign is opposing).
    if [initial,final_axis].into_iter().filter_map(|v|v.try_normalize()).any(|axis|
        [a,b].into_iter().all(|p|(from-p).dot(axis).min((to-p).dot(axis))>expanded))
    {return true;}
    initial.length_squared()>1e-12 && initial.dot(to-from)>q15_guard
}
impl Background {
    /// Same dry A1 Type-E mountain face and original 914 masks as the
    /// cold edge scope, farther down the initial ordinary entry. The
    /// first world contact is not implied by this independent proof.
    pub(crate) fn a1_held_upper_914_away(
        &self,shape:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<bool>>{
        let s=Vec3::from_array(shape.sphere_center);
        let d=Vec3::from_array(shape.delta);
        let e=s+d;
        let q=shape.probe;
        let radius=0.512;
        if self.a1_crest_original_island().is_none() || !s.is_finite() || !d.is_finite()
            || q.query_word!=914 || q.surface_filter()!=(0x0400,0) || q.radius!=0.5
            || q.tolerance!=0.001 || d.y!=0. || d.x>=0.
            || !(0.0005..=0.09).contains(&d.length())
            || !(26.47..=27.94).contains(&s.x) || !(10.99..=11.38).contains(&s.z)
            || !((13.81..=13.89).contains(&s.y)||(14.56..=14.64).contains(&s.y))
            || !self.a1_crest_primaries_clear(s,d,radius)
        {return Ok(None);}
        let (from,to)=(s.as_dvec3(),e.as_dvec3());
        let raw=d.as_dvec3();
        let delta=to-from;
        // The packed point is clipped in rounded world space, but
        // 301DF0 compares against the real request. Bound the rounding
        // difference separately from quantized normal error.
        let margin=raw.abs().element_sum()*4./32768.+(raw-delta).length()+2e-8;
        let radial=f64::from(radius)*margin;
        for (i,g,lut) in self.candidate_groups(s,d,radius)? {
            for (f,face) in lut.faces.iter().enumerate() {
                let tri=face.vertices;
                if q.type_e_candidate_pat(face.native_surface).is_none()
                    || jungle_vine_4018_shape_axis_clear(from,to,f64::from(radius),tri)
                {continue;}
                if i!=45 || g!=3 || !matches!(f,3|4|9|12|13) || (face.native_surface,face.native_flags)!=(3,0) {
                    return Ok(None);
                }
                let [a,b,c]=tri.map(|v|v.as_dvec3());
                let Some(up)=(b-a).cross(c-a).try_normalize() else{return Ok(None);};
                // Projection onto this face removes only a multiple
                // of up, leaving every signed in-plane edge inequality
                // unchanged. A common strictly outside edge at both
                // endpoints excludes the face across the entire cast;
                // its finite edge/vertex features still need proof.
                let plane_unreachable=[(a,b),(b,c),(c,a)].into_iter().any(|(u,v)| {
                    let edge=v-u;
                    let guard=edge.length()*0.00002;
                    [from,to].into_iter().all(|p|edge.cross(p-u).dot(up)< -guard)
                });
                if up.y<=0.9 || (from-a).dot(up)<=0. || (up.dot(delta)<=margin && !plane_unreachable)
                    || [(a,b),(b,c),(c,a),(a,a),(b,b),(c,c)].into_iter()
                        .any(|(u,v)|!a1_crest_convex_feature_clear(from,to,u,v,f64::from(radius),radial))
                {return Ok(Some(false));}
            }
        }
        Ok(Some(true))
    }
}

impl Background {
    /// Original 786 Type-E first-front-contact for the two dry A1
    /// interiors. Later grazing edges don't veto support if every
    /// competing face/edge is separated until strictly after this
    /// original admissible, upward-facing clip.
    pub(crate) fn a1_held_786_isolated_interior(
        &self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<A1UpperSupportVote>>{
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let probe=query.probe;
        if self.a1_crest_original_island().is_none() || !start.is_finite()
            || probe.query_word!=786 || probe.surface_filter()!=(0,0)
            || probe.radius!=0.1 || probe.tolerance!=0. || delta!=Vec3::NEG_Y*0.4
            || !(26.47..27.94).contains(&start.x) || !(10.99..11.40).contains(&start.z)
            || !(13.68..13.73).contains(&start.y)
            || !self.a1_crest_primaries_clear(start,delta,0.112)
        {return Ok(None);}
        let Some(group)=self.islands.get(45).filter(|i|i.groups.len()==63)
            .and_then(|i|i.groups.get(3))
        else{return Ok(None);};
        let (from,by)=(start.as_dvec3(),delta.as_dvec3());
        let r=f64::from(probe.radius);
        // 3012E4 applies strict unpadded score > -.001 after the .01
        // Type-E candidate stage. Keep a guard even beyond that radius.
        let exclusion=0.10105;
        for lane in [13,3] {
            let Some(face)=group.faces.get(lane)
                .filter(|f|(f.native_surface,f.native_flags)==(3,0))
            else{return Ok(None);};
            let [a,b,c]=face.vertices.map(|v|v.as_dvec3());
            let Some(n)=(b-a).cross(c-a).try_normalize()else{continue;};
            if n.y<=0.9 {continue;}
            let h=(from-a).dot(n);
            let t=(h-r)/(-by.dot(n));
            if !(0.001..0.998).contains(&t) {continue;}
            let point=from+by*t-r*n;
            let end=from+by*(t+0.001);
            let edges=[(a,b),(b,c),(c,a)];
            if !edges.into_iter().all(|(u,v)|{
                let edge=v-u;
                let l=edge.length();
                if l<=1e-7 || edge.cross(point-u).dot(n)<=l*0.00002 {return false;}
                // The entire center prefix, not just the footprint,
                // is separated from this finite edge by one fixed axis.
                let nearest=u+edge*((end-u).dot(edge)/(l*l)).clamp(0.,1.);
                let Some(axis)=(end-nearest).try_normalize()else{return false;};
                [u,v].into_iter().all(|p|(from-p).dot(axis).min((end-p).dot(axis))>exclusion)
            }){continue;}
            let mut isolated=true;
            for (i,g,list) in self.candidate_groups(start,end.as_vec3()-start,0.112)? {
                for (k,f) in list.faces.iter().enumerate() {
                    if (i,g,k)==(45,3,lane) || probe.type_e_candidate_pat(f.native_surface).is_none()
                       || sphere_prefix_strictly_separated(from,end,exclusion,f.vertices)
                    {continue;}
                    isolated=false;
                }
            }
            if isolated {
                return Ok(Some(A1UpperSupportVote{restrict_fast_mix:false,supported:true}));
            }
        }
        Ok(None)
    }
}

impl Background {
    /// Exact dry A1 ridge steering query. Test original Type-5
    /// triangles, not their whole tilted package boxes, and preserve
    /// the Type-E PAT qualifier with the outward sphere margin.
    pub(crate) fn a1_held_turn_background_clear(
        &self,shape:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<bool>>{
        let start=Vec3::from_array(shape.sphere_center);
        let delta=Vec3::from_array(shape.delta);
        let end=start+delta;
        let probe=shape.probe;
        let radius=0.223;
        if self.a1_crest_original_island().is_none()
            || !start.is_finite() || !delta.is_finite() || delta.y!=0. || delta.x>=0.
            || !(0.69..=0.71).contains(&delta.length())
            || probe.query_word!=3986 || probe.surface_filter()!=(0x0400,0)
            || probe.radius!=0.2 || probe.tolerance!=0.
            || !(26.47..27.94).contains(&start.x) || !(10.99..11.40).contains(&start.z)
            || !((14.00..14.10).contains(&start.y)||(14.70..14.80).contains(&start.y))
        {return Ok(None);}
        if !self.a1_crest_primaries_clear(start,delta,radius) {
            return Ok(Some(false));
        }
        let (from,to)=(start.as_dvec3(),end.as_dvec3());
        for (_,_,group) in self.candidate_groups(start,delta,radius)? {
            for face in &group.faces {
                if probe.type_e_candidate_pat(face.native_surface).is_some()
                    && !sphere_prefix_strictly_separated(from,to,f64::from(radius),face.vertices)
                {return Ok(Some(false));}
            }
        }
        Ok(Some(true))
    }
}

impl Background {
    /// 3012E4 rejects an original raw score not strictly above -.001.
    /// The .1 primary sphere uses its unpadded radial distance for
    /// that score; broadphase .11 and row existence are distinct.
    /// This proof only supplies a *miss* for the authorized A1 dry
    /// role, never its needed 2DE8F8 fallback outcome.
    pub(crate) fn a1_held_warm_786_separated(
        &self,q:crate::uc1_player_graph::GroundCollisionSupportQuery,
    )->Result<Option<bool>> {
        let s=Vec3::from_array(q.origin);
        let d=Vec3::from_array(q.delta);
        let e=s+d;
        if self.a1_crest_original_island().is_none() || !s.is_finite()
            || q.probe.query_word!=786 || q.probe.surface_filter()!=(0,0)
            || q.probe.radius!=0.1 || q.probe.tolerance!=0.0 || d!=Vec3::NEG_Y*0.4
            || !(26.19..26.62).contains(&s.x) || !(11.22..11.55).contains(&s.z)
            || !(13.68..13.72).contains(&s.y) || !self.a1_crest_primaries_clear(s,d,0.112)
        {return Ok(None);}
        // All eligible finite triangles (not just the selected group):
        // their whole sweep must be strictly outside the maximum
        // accepted .101 sphere + independent encoding margin.
        let (from,to)=(s.as_dvec3(),e.as_dvec3());
        for (_,_,g) in self.candidate_groups(s,e-s,0.112)? {
            for face in &g.faces {
                if q.probe.type_e_candidate_pat(face.native_surface).is_none() {continue;}
                if !jungle_vine_4018_shape_axis_clear(from,to,0.10105,face.vertices) {
                    return Ok(Some(false));
                }
            }
        }
        Ok(Some(true))
    }
}

impl Background {
    /// Geometry only: authenticate the positive Type-E interior
    /// selected by the *separate* 786/mask0400/r10=1 secondary.
    /// Emitted second sweep and the .4 support vote are not implied.
    pub(crate) fn a1_secondary_initial_plane(
        &self,q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<A1ColdSharedEdge>>{
        let s=Vec3::from_array(q.sphere_center);
        let d=Vec3::from_array(q.delta);
        if self.a1_crest_original_island().is_none() || !s.is_finite() || d!=Vec3::NEG_Y*0.5
            || q.probe.query_word!=786 || q.probe.surface_filter()!=(0x400,0)
            || q.probe.radius!=0.5 || q.probe.tolerance!=0.001
            || !(26.28..26.64).contains(&s.x) || !(13.83..13.87).contains(&s.y)
            || !(11.33..11.46).contains(&s.z) || !self.a1_crest_primaries_clear(s,d,0.512)
        {return Ok(None);}
        let Some(g)=self.islands.get(45).and_then(|i|i.groups.get(3))else{return Ok(None);};
        let Some(hit)=g.faces.get(3).filter(|i|(i.native_surface,i.native_flags)==(3,0))
        else{return Ok(None);};
        let [a,b,c]=hit.vertices.map(|v|v.as_dvec3());
        let Some(n)=(b-a).cross(c-a).try_normalize()else{return Ok(None);};
        let from=s.as_dvec3(); let by=d.as_dvec3();
        let h=(from-a).dot(n);
        let t=(h-0.5)/-by.dot(n);
        if n.y<0.95 || !(0.28..0.45).contains(&t) {return Ok(None);}
        let clipped=from+by*t;
        let contact=clipped-0.5*n;
        if ![(a,b),(b,c),(c,a)].into_iter().all(|(u,v)| {
            let edge=v-u;
            edge.cross(contact-u).dot(n)>edge.length()*0.0001
        }){return Ok(None);}
        // Require every other registered face to be provably behind
        // this positive plane's unpadded score at its *clipped* end.
        // An extended untrimmed segment is not the reducer's slot.
        for (i,g,part) in self.candidate_groups(s,(by*t).as_vec3(),0.512)? {
            for (f,face) in part.faces.iter().enumerate() {
                if (i,g,f)==(45,3,3) || q.probe.type_e_candidate_pat(face.native_surface).is_none() {continue;}
                if !jungle_vine_4018_shape_axis_clear(from,clipped,0.500035,face.vertices) {
                    return Ok(None);
                }
            }
        }
        let normal_q15=n.to_array().map(|x|(x*32768.).trunc().clamp(-32768.,32767.)as i16);
        Ok(Some(A1ColdSharedEdge {clip_distance:(t*0.5)as f32,world_contact:contact.as_vec3().to_array(),normal_q15}))
    }
}

impl Background {
    /// Narrow closure of the original r10=1 dry-A1 retry. Full
    /// .01 staging stays in the candidate search. The measured seven
    /// native near rows all clear the separate unpadded .5 sweep,
    /// including their finite edge and vertex features. Any other
    /// staged participant or grazing an unpadded feature stays unknown.
    pub(crate) fn a1_secondary_retry_miss(
        &self,q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<bool>>{
        let s=Vec3::from_array(q.sphere_center);
        let d=Vec3::from_array(q.delta);
        let e=s+d;
        let qq=q.probe;
        if self.a1_crest_original_island().is_none() || !s.is_finite() || !d.is_finite()
            || qq.query_word!=786 || qq.surface_filter()!=(0x400,0)
            || qq.radius!=0.5 || qq.tolerance!=0.001 || d.x>=0. || d.y>=0.
            || !(0.30..0.38).contains(&d.length())
            || !(26.45..26.64).contains(&s.x) || !(11.34..11.41).contains(&s.z)
            || !((13.67..13.72).contains(&s.y)||(14.42..14.47).contains(&s.y))
            || !self.a1_crest_primaries_clear(s,d,0.512)
        {return Ok(None);}
        let (from,to)=(s.as_dvec3(),e.as_dvec3());
        for (i,g,group) in self.candidate_groups(s,d,0.512)? {
            for (f,face) in group.faces.iter().enumerate() {
                if qq.type_e_candidate_pat(face.native_surface).is_none()
                    || sphere_prefix_strictly_separated(from,to,0.51005,face.vertices)
                {continue;}
                if i!=45 || !matches!((g,f),(2,3|4|6|7)|(3,1|3|4))
                    || (face.native_surface,face.native_flags)!=(3,0)
                    || !jungle_vine_4018_shape_axis_clear(from,to,0.50005,face.vertices)
                {return Ok(None);}

            }
        }
        Ok(Some(true))
    }
}

impl Background {
    pub(crate) fn a1_secondary_upper_initial_clear(
        &self,q:crate::uc1_player_graph::GroundCollisionWorldSweep,
    )->Result<Option<bool>> {
        let s=Vec3::from_array(q.sphere_center);
        let d=Vec3::from_array(q.delta);
        let qq=q.probe;
        if self.a1_crest_original_island().is_none() || !s.is_finite() || d!=Vec3::NEG_Y*0.5
            || qq.query_word!=786 || qq.surface_filter()!=(0x400,0)
            || qq.radius!=0.5 || qq.tolerance!=0.001
            || !(26.45..26.64).contains(&s.x) || !(14.58..14.62).contains(&s.y)
            || !(11.34..11.41).contains(&s.z)
            || !self.a1_crest_primaries_clear(s,d,0.512)
        {return Ok(None);}
        for (_,_,g) in self.candidate_groups(s,d,0.512)? {
            for face in &g.faces {
                if qq.type_e_candidate_pat(face.native_surface).is_some()
                    && !sphere_prefix_strictly_separated(s.as_dvec3(),(s+d).as_dvec3(),
                        0.51005,face.vertices)
                {return Ok(Some(false));}
            }
        }
        Ok(Some(true))
    }
}
