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

    fn a0_east_primary_contact(&self,query:crate::uc1_player_graph::GroundCollisionSupportQuery,
        lane:(usize,usize),neighbor:Option<(usize,usize)>,tag:(u16,u16))
        ->Result<Option<(f32,[i16;3],u16)>>
    {
        let start=Vec3::from_array(query.origin);
        let delta=Vec3::from_array(query.delta);
        let radius=query.probe.radius;
        if query.probe.query_word!=786 || query.probe.surface_filter()!=(0,0)
            || query.probe.tolerance!=0. || radius!=0.1 || delta!=Vec3::new(0.,-0.4,0.)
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
            if n.y<=0.405 || denom<=0. {return Ok(None);}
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
            || radius!=0.1 || delta!=Vec3::new(0.,-0.4,0.) || !start.is_finite()
            || !(0. ..1.).contains(&fraction)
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
