// SPDX-License-Identifier: MPL-2.0
//! Collision geometry, surface attributes (PAT) and climb-edge feature
//! databases of packages.
//!
//! - `COLLISION_DATA_FOREGROUND` (art groups, `mesh.collision.NAME`): `{0x1001,
//!   n, entry*[n]}`; an entry (0x30 bytes) holds a locator, the joint index
//!   at +0x20 (−1 none), the collision wrapper at +0x28 and an optional PAT
//!   override at +0x2c (unused in the data). Item login `sub_47928`; bodies
//!   are placed at their joint (`sub_3E76F4`), so shapes and feature
//!   databases are joint-local and the bind pose brings them to the
//!   art-group frame of the render meshes.
//! - Wrapper (`sub_3B7C10`): `{size, hasHeader, (rt) body, (rt) data,
//!   featureDb*, flags}`; the Havok 6.1 packfile follows at +0x20 with a
//!   header (+0x10 without). Its contents are an `hkpRigidBody`.
//! - `COLLISION_DATA_HAVOK_BG` (levels, login `sub_3B6EE0`): version at +0
//!   (≤ 1: an empty stub), `{matIndexBase* (u8 per triangle), PAT u64*,
//!   count}` records at +4, `TrianglesSubpart*` at +8 and their count at
//!   +0xc; vertices are float3 metres in the render meshes' space.
//! - Feature databases (`FEATURE_DB_2` of levels, wrapper +0x10 of props):
//!   `{edges*, count, corners*, count, info*, edge tree*, corner tree*}`;
//!   edges are 64 bytes `{p0, p1, n0 top-face normal, n1 wall normal, 0, 0,
//!   u16 prev, u16 next, u16 flags, u16 index}` (`sub_4F8A18`,
//!   `sub_4F8318`), corners 52 bytes `{p0, p1, n0, n1, u16 flags, u16
//!   index}`. Edges are built offline; the player query keeps an edge whose
//!   top normal is within 45° of up (`dot ≥ 0.707`).
//!
//! PAT low word: bits 0–5 surface type, flag bits 6 PlayerKill, 7 NoStand,
//! 8 SeeThru, 9 ShootThru, 10 PassThru, 11 Damageable, 12 Stairs, 13
//! CamPassThru, 14 Water, 15 NoWallJump, 16 HearThru, 17 Snow, 18
//! CameraBlockNear, 23 NoOcclude, 26 EdgeVault, 27 NoEdgeGrab, 28 NoCover,
//! 29 NoPlyrCover (flag name table EBOOT 0xd6c9e0, `sub_37907C`; debug
//! categories `sub_3EE7C4`).
use crate::mesh::Loaded;
use anyhow::{Context, Result, ensure};
use glam::{Mat4, Vec3};
use std::collections::HashMap;

pub const PAT_NO_STAND: u32 = 1 << 7;
pub const PAT_PASS_THRU: u32 = 1 << 10;
pub const PAT_CAM_PASS_THRU: u32 = 1 << 13;
pub const PAT_WATER: u32 = 1 << 14;
pub const PAT_SNOW: u32 = 1 << 17;
pub const PAT_NO_EDGE_GRAB: u32 = 1 << 27;

/// Surface type names by PAT bits 0–5 (the EBOOT's name table at
/// 0xe12890). Bullet impact and decal tables (`bullet-settings`) key their
/// effects by these names.
pub const SURFACES: [&str; 41] = [
    "void", "stone", "stone-rough", "stone-mossy", "stone-rubble", "stone-no-explosion", "grass", "dirt", "clay", "gravel", "mud", "jungle-floor", "wood-thick", "wood-hollow", "heavy-plank", "wood-creaky", "metal-bright", "metal-car", "metal-deep", "metal-dense", "metal-diamond", "metal-hollow", "metal-sheet", "metal-stairs", "metal-thick-grate", "metal-thin-grate", "metal-woody", "snow-packed", "snow-deep", "snow-slush", "ice", "ice-cracked", "glass", "tile", "rubber-tire", "straw-mat", "train-seat", "bones", "water-surface", "metal-shield", "carpet",
];

/// The surface type name of a PAT word (`void` past the table).
pub fn surface_name(pat: u32) -> &'static str {
    SURFACES.get((pat & 0x3f) as usize).copied().unwrap_or("void")
}

/// A collision triangle with its PAT low word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    pub vertices: [Vec3; 3],
    pub pat: u32,
}

/// A climb edge (or a wall corner) in the frame of its collision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub p0: Vec3,
    pub p1: Vec3,
    /// Edge: top-face normal; corner: wall normal A.
    pub n0: Vec3,
    /// Edge: wall (front) normal; corner: wall normal B.
    pub n1: Vec3,
    pub prev: Option<usize>,
    pub next: Option<usize>,
    pub flags: u16,
}

/// Links in a native feature database start at zero. Preserve that namespace
/// when joining databases from multiple joints or level packages.
pub(crate) fn append_edges(destination: &mut Vec<Edge>, source: &[Edge]) {
    let base = destination.len();
    destination.extend(source.iter().map(|edge| Edge {
        prev: edge.prev.map(|index| base + index),
        next: edge.next.map(|index| base + index),
        ..*edge
    }));
}

/// Edge flags (`sub_62EC50` prints them): `EdgeNoSwing` 0x1,
/// `EdgeCanStand` 0x2, `EdgeCanHang` 0x4, `EdgeResistWalk` 0x8,
/// `EdgeCanUseLowCover` 0x10, `EdgeLadder` 0x20, `EdgeNoJumpAim` 0x40,
/// `EdgeForeground` 0x2000, `EdgeLoop` 0x4000, `EdgeDummy` 0x8000.
/// `EdgeNoSwing`: a hang without swinging (ledges against a wall). Hang
/// edges without it include bars but also wall holds (the prologue car's
/// floor beams), so bars are also tested for a wall below.
pub const EDGE_NO_SWING: u16 = 0x1;
pub const EDGE_CAN_STAND: u16 = 0x2;
pub const EDGE_CAN_HANG: u16 = 0x4;
pub const EDGE_LADDER: u16 = 0x20;

pub(crate) const MIN_SHIMMY_TRAVEL: f32 = f32::from_bits(0x3dd7_0a3e);
pub(crate) const FULL_SHIMMY_TRAVEL: f32 = 0.55;

/// Necessary free-path test for an ordinary ledge shuffle, *not* for
/// explicit corner actions. 599B40 and 59B7B8 → 59B268 (sync and queued)
/// measure travel in the requested direction on this owner's feature
/// chain. This is the no-obstruction bound: the retail sweeps can shorten
/// it further. 5A62D4 rejects values below the actual TOC float DB8634.
pub(crate) fn has_shimmy_room(edges: &[Edge], start: usize, s: f32, travel: Vec3) -> bool {
    shimmy_travel(edges, start, s, travel) >= MIN_SHIMMY_TRAVEL
}

// 5A5F14 also clamps the live input, not its derivative, by travel / .55.
// Past that distance an unobstructed extension cannot affect the result.
pub(crate) fn shimmy_travel(edges: &[Edge], start: usize, s: f32, travel: Vec3) -> f32 {
    const END_RESERVE: f32 = 0.05;
    let Some(mut e) = edges.get(start) else { return 0. };
    let axis = e.p1 - e.p0;
    let forward = axis.dot(travel) > 0.;
    let length = axis.length();
    let mut room = if forward { length - s } else { s }.clamp(0., length);
    // The reserve is subtracted on a terminal extension, not for an
    // unlinked current edge. Bound traversal even on a malformed cycle.
    for depth in 0..edges.len() {
        if room >= FULL_SHIMMY_TRAVEL + END_RESERVE { return FULL_SHIMMY_TRAVEL; }
        let link = if forward { e.next } else { e.prev };
        if link == Some(start) { return room; }
        let next = link.and_then(|i| edges.get(i)).filter(|n| {
            n.flags & (EDGE_CAN_HANG | EDGE_LADDER) != 0 && n.n1.dot(e.n1) >= 0.35
        });
        let Some(n) = next else {
            return if depth == 0 { room } else { (room - END_RESERVE).max(0.) };
        };
        room += n.p0.distance(n.p1);
        e = n;
    }
    // Incomplete/cyclic data does not establish a blocked end.
    FULL_SHIMMY_TRAVEL
}

/// Necessary reach bound for a static grip, not a replacement for the
/// collision probes. 587D08 -> 6C5F50 projects the AP along +/- tangent
/// by .20 + .25 * (1 - hit_fraction) on a successful side sweep. The
/// queued 6C653C -> 6C56B0 tests center and +/- .25 instead. Both feed
/// 59AA48: a projection inside the source returns that *same* feature;
/// it cannot borrow the standing bit from a distant member of the chain.
/// Keep the chain test at a reachable seam; the bound alone cannot tell
/// us which projection cleared collision or which path the job used.
pub(crate) fn level_pullup_has_linked_stand(edges: &[Edge], start: usize, s: f32) -> bool {
    const MAX_REACH: f32 = 0.20 + 0.25;
    let Some(e) = edges.get(start) else { return false };
    if e.flags & EDGE_CAN_STAND != 0 { return true; }
    let reaches_prev = e.prev.is_some() && s <= MAX_REACH;
    let reaches_next = e.next.is_some() && e.p0.distance(e.p1) - s <= MAX_REACH;
    (reaches_prev || reaches_next) && chain_has_standing_edge(edges, start)
}

/// A necessary condition for the retail 0x587d08 pull-up off an unflagged
/// grip. 0x6c5f50 (and the alternate 0x6c56b0) submit that same grip to
/// 0x59aa48: candidate projection follows the original feature links
/// (0x5072e4 copies the owner and selects +0x38/+0x3a). Both paths test
/// bit 1 on the resulting feature. A nearby surface or *another* feature
/// database is never a substitute. Passing this gate alone is not a pull-up.
pub(crate) fn chain_has_standing_edge(edges: &[Edge], start: usize) -> bool {
    if start >= edges.len() { return false; }
    // Small prop DBs include the prologue's 12-edge handrail. Stay entirely
    // on the stack for those. Keep the general path bounded even on cycles.
    if edges.len() <= 64 {
        let mut todo = 1u64 << start;
        let mut seen = 0u64;
        while todo != 0 {
            let i = todo.trailing_zeros() as usize;
            seen |= 1u64 << i;
            let e = &edges[i];
            if e.flags & EDGE_CAN_STAND != 0 { return true; }
            for n in [e.prev, e.next].into_iter().flatten().filter(|&n| n < edges.len()) {
                todo |= 1u64 << n;
            }
            todo &= !seen;
        }
    } else {
        let mut todo = vec![start];
        let mut seen = std::collections::HashSet::new();
        while let Some(i) = todo.pop() {
            if !seen.insert(i) { continue; }
            let Some(e) = edges.get(i) else { continue };
            if e.flags & EDGE_CAN_STAND != 0 { return true; }
            todo.extend([e.prev, e.next].into_iter().flatten());
        }
    }
    false
}

#[derive(Clone, Debug, Default)]
pub struct FeatureDb {
    pub edges: Vec<Edge>,
    pub corners: Vec<Edge>,
    /// Per-edge native neighborhood membership. The unindexed path checks the
    /// moving top normal at query time; an indexed DB visits its actual leaves.
    pub(crate) query: Vec<EdgeQuery>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EdgeQuery { #[default] Linear, TreeLeaf, NotInTree }
impl EdgeQuery {
    pub(crate) fn accepts(self, edge: &Edge) -> bool {
        match self { Self::Linear => edge.n0.y >= 0.707, Self::TreeLeaf => true, Self::NotInTree => false }
    }
}

impl Edge {
    pub(crate) fn transformed(self, m: Mat4) -> Self {
        Self { p0: m.transform_point3(self.p0), p1: m.transform_point3(self.p1),
            n0: m.transform_vector3(self.n0).normalize_or_zero(), n1: m.transform_vector3(self.n1).normalize_or_zero(), ..self }
    }
}

impl FeatureDb {
    pub fn transformed(&self, m: Mat4) -> Self {
        Self { query: self.query.clone(), edges: self.edges.iter().map(|e| e.transformed(m)).collect(), corners: self.corners.iter().map(|e| e.transformed(m)).collect() }
    }
}

/// One collision object: its triangles and feature database in the
/// art-group (prop) or world (level) frame.
#[derive(Clone, Debug, Default)]
pub struct Object {
    /// hkpRigidBody embedded motion discriminator (+0xe8); absent for level geometry.
    pub motion_type: Option<u8>,
    pub mass_frame: Option<crate::prop_motion::MassFrame>,
    /// For an articulated body: source-animation joint and fixed-body attachments.
    pub attachments: Vec<crate::prop_motion::Attachment>,
    pub render_joint: Option<crate::prop_motion::DrivenJoint>,
    pub joint: Option<usize>,
    pub triangles: Vec<Triangle>,
    pub features: FeatureDb,
}

const MAX_TRIANGLES: usize = 1 << 22;
const MAX_FEATURES: u32 = 1 << 18;

pub fn feature_db(p: &Loaded, at: usize) -> Result<FeatureDb> {
    let (edges, corners) = (p.u32(at + 4)?, p.u32(at + 12)?);
    ensure!(edges <= MAX_FEATURES && corners <= MAX_FEATURES, "ND feature count");
    let v = |o: usize| -> Result<Vec3> { Ok(Vec3::new(p.f32(o)?, p.f32(o + 4)?, p.f32(o + 8)?)) };
    let link = |index: u16| -> Result<Option<usize>> {
        ensure!(index == u16::MAX || u32::from(index) < edges, "ND edge link outside feature database");
        Ok((index != u16::MAX).then_some(usize::from(index)))
    };
    let edges = if edges == 0 {
        Vec::new()
    } else {
        let base = p.ptr(at)?;
        (0..edges as usize)
            .map(|i| {
                let e = base + 64 * i;
                Ok(Edge { p0: v(e)?, p1: v(e + 0xc)?, n0: v(e + 0x18)?, n1: v(e + 0x24)?, prev: link(p.u16(e + 0x38)?)?, next: link(p.u16(e + 0x3a)?)?, flags: p.u16(e + 0x3c)? })
            })
            .collect::<Result<_>>()?
    };
    let corners = if corners == 0 {
        Vec::new()
    } else {
        let base = p.ptr(at + 8)?;
        (0..corners as usize)
            .map(|i| {
                let c = base + 52 * i;
                Ok(Edge { p0: v(c)?, p1: v(c + 0xc)?, n0: v(c + 0x18)?, n1: v(c + 0x24)?, prev: None, next: None, flags: p.u16(c + 0x30)? })
            })
            .collect::<Result<_>>()?
    };
    // 0x4f8318 takes two distinct paths. In an authored sphere tree only
    // the leaf ids participate (0x4f5b38 child-pointer table +0x10).
    // Without one the scan checks dot(transform^-1 * up, n0) >= 0.707.
    let mut query = vec![EdgeQuery::Linear; edges.len()];
    if !edges.is_empty() && let Ok(root) = p.ptr(at + 20) {
        query.fill(EdgeQuery::NotInTree);
        let mut seen = std::collections::HashSet::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if !seen.insert(node) { continue; }
            ensure!(seen.len() <= MAX_FEATURES as usize * 2, "ND edge tree node count");
            let count = usize::from(p.u16(node + 20)?);
            if count == 0 {
                let index = usize::from(p.u16(node + 22)?);
                *query.get_mut(index).context("ND edge tree leaf outside edge table")? = EdgeQuery::TreeLeaf;
            } else {
                let children = p.ptr(node + 16)?;
                for i in 0..count { stack.push(p.ptr(children + i*4)?); }
            }
        }
    }
    Ok(FeatureDb { edges, corners, query })
}

/// A Havok 6.1.0 binary packfile (big-endian, 4-byte pointers) inside
/// package data: pointer fix-ups and object classes.
struct Packfile<'a> {
    b: &'a [u8],
    pointers: HashMap<usize, usize>,
    classes: HashMap<usize, String>,
    root: usize,
}

fn be32(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(b.get(at..at + 4).context("ND Havok read outside package")?.try_into()?))
}

impl<'a> Packfile<'a> {
    fn read(b: &'a [u8], base: usize) -> Result<Self> {
        ensure!(b.get(base..base + 8) == Some(&[0x57, 0xe0, 0xe0, 0x57, 0x10, 0xc0, 0xc0, 0x10][..]), "ND Havok packfile magic");
        let i32_at = |o: usize| be32(b, o).map(|v| v as i32);
        let sections = i32_at(base + 20)?;
        ensure!((1..=16).contains(&sections), "ND Havok section count");
        let (contents_section, contents_offset) = (i32_at(base + 24)? as usize, i32_at(base + 28)? as usize);
        let mut starts = Vec::new();
        let mut headers = Vec::new();
        for i in 0..sections as usize {
            let o = base + 64 + 48 * i;
            let w: Vec<usize> = (0..7).map(|k| be32(b, o + 20 + 4 * k).map(|v| v as usize)).collect::<Result<_>>()?;
            starts.push(base + w[0]);
            headers.push(w);
        }
        let (mut pointers, mut classes) = (HashMap::new(), HashMap::new());
        for (i, w) in headers.iter().enumerate() {
            let d = starts[i];
            let (local, global, virt, exports) = (w[1], w[2], w[3], w[4]);
            ensure!(local <= global && global <= virt && virt <= exports && d + exports <= b.len(), "ND Havok fix-up tables");
            for o in (d + local..d + global).step_by(8) {
                let (src, dst) = (i32_at(o)?, i32_at(o + 4)?);
                if src >= 0 {
                    pointers.insert(d + src as usize, d + dst as usize);
                }
            }
            for o in (d + global..d + virt).step_by(12) {
                let (src, section, dst) = (i32_at(o)?, i32_at(o + 4)?, i32_at(o + 8)?);
                if src >= 0 {
                    pointers.insert(d + src as usize, starts.get(section as usize).context("ND Havok section")? + dst as usize);
                }
            }
            for o in (d + virt..d + exports).step_by(12) {
                let (object, section, name) = (i32_at(o)?, i32_at(o + 4)?, i32_at(o + 8)?);
                if object >= 0 {
                    let at = starts.get(section as usize).context("ND Havok section")? + name as usize;
                    let end = b.get(at..).and_then(|s| s.iter().take(64).position(|c| *c == 0)).context("ND Havok class name")?;
                    classes.insert(d + object as usize, String::from_utf8_lossy(&b[at..at + end]).into_owned());
                }
            }
        }
        let root = starts.get(contents_section).context("ND Havok contents section")? + contents_offset;
        Ok(Self { b, pointers, classes, root })
    }
    fn ptr(&self, at: usize) -> Result<usize> {
        self.pointers.get(&at).copied().with_context(|| format!("ND Havok pointer at {at:#x}"))
    }
    fn u32(&self, at: usize) -> Result<u32> {
        be32(self.b, at)
    }
    fn f32(&self, at: usize) -> Result<f32> {
        self.u32(at).map(f32::from_bits)
    }
    fn vec3(&self, at: usize) -> Result<Vec3> {
        Ok(Vec3::new(self.f32(at)?, self.f32(at + 4)?, self.f32(at + 8)?))
    }
    /// `hkArray {data*, size, capacity}`: data and size (no data when empty).
    fn array(&self, at: usize) -> Result<(usize, usize)> {
        let n = self.u32(at + 4)? as usize;
        ensure!(n <= MAX_TRIANGLES, "ND Havok array size");
        Ok((if n == 0 { 0 } else { self.ptr(at)? }, n))
    }

    fn is_convex(&self,at:usize,depth:usize)->bool {
        match self.classes.get(&at).map(String::as_str) {
            Some("hkpBoxShape"|"hkpConvexVerticesShape")=>true,
            Some("hkpConvexTranslateShape") if depth<16=>self.ptr(at+0x18).is_ok_and(|c|self.is_convex(c,depth+1)),
            _=>false,
        }
    }
    fn gadget(&self, s:&crate::skeleton::Skeleton)->Result<crate::gadget::Definition>{
        use crate::gadget::{Definition,Body,Cone};
        let class=|o:usize,n:&str| self.classes.get(&o).is_some_and(|v|v==n);
        let (&rag,_)=self.classes.iter().find(|(_,v)|v.as_str()=="hkaRagdollInstance").context("accessory ragdoll")?;
        let (list,n)=self.array(rag+8)?; ensure!(n>1 && n<=128,"accessory body count");
        let (ix,nj)=self.array(rag+32)?;let es=self.ptr(rag+44)?;
        let (&mapper,_)=self.classes.iter().find(|(o,n)|n.as_str()=="hkaSkeletonMapperData"&&self.pointers.get(o)==Some(&es)).context("accessory render mapper")?;
        let (maps,nm)=self.array(mapper+8)?;
        let matrix=|o:usize| -> Result<Mat4> { Ok(Mat4::from_cols(self.vec3(o)?.extend(0.),self.vec3(o+16)?.extend(0.),self.vec3(o+32)?.extend(0.),self.vec3(o+48)?.extend(1.))) };
        let body_ptrs=(0..n).map(|i|self.ptr(list+4*i)).collect::<Result<Vec<_>>>()?;
        let mut bodies=vec![];
        for (i,&r) in body_ptrs.iter().enumerate(){
            let shape=self.ptr(r+16)?;ensure!(class(r,"hkpRigidBody")&&class(shape,"hkpCapsuleShape"),"unsupported accessory shape");
            let j=(0..nj).find(|j|self.u32(ix+4*j).ok()==Some(i as u32)).context("accessory ragdoll bone")?;
            let e=(0..nm).map(|m|maps+64*m).find(|e|self.b.get(*e..*e+2)==Some(&(j as u16).to_be_bytes())).context("accessory mapped bone")?;
            let render=u16::from_be_bytes(self.b[e+2..e+4].try_into()?) as usize;
            ensure!(render<s.names.len(),"accessory mapper joint out of render rig");
            let inv=self.f32(r+428)?;let bind=matrix(r+0xf0)?;let radius=self.f32(shape+16)?;
            ensure!(inv.is_finite()&&inv>=0.&&radius>0.&&radius.is_finite()&&bind.is_finite(),"accessory body data");
            bodies.push(Body{joint:render,bind,mass:(inv>0.).then(||inv.recip()),ends:[self.vec3(shape+32)?,self.vec3(shape+48)?],radius});
        }
        let(c,nc)=self.array(rag+20)?;let mut cones=vec![];
        for i in 0..nc {
            let slot=c+4*i;
            let Some(&c)=self.pointers.get(&slot) else {ensure!(self.u32(slot)?==0,"invalid accessory constraint slot");continue};
            let d=self.ptr(c+12)?;
            ensure!(class(d,"hkpRagdollConstraintData")&&self.b[d+16..d+18]==[0,2],"unsupported accessory constraint");
            let indices=[self.ptr(c+20)?,self.ptr(c+24)?].map(|v|body_ptrs.iter().position(|b|*b==v));
            let [Some(a),Some(b)]=indices else {anyhow::bail!("accessory joint body reference")};
            let twist=[self.f32(d+0x104)?,self.f32(d+0x108)?];let swing=self.f32(d+0x11c)?;
            let plane=[self.f32(d+0x12c)?,self.f32(d+0x130)?];
            // These three hair constraints all have a plane range enclosing
            // their cone. A narrower independent plane needs a different solver.
            ensure!(plane[0]<=-swing&&swing<=plane[1]&&self.b[d+0xa2]==0,"unsupported independent plane or angular motor");
            cones.push(Cone{ab:[a,b],frames:[matrix(d+32)?,matrix(d+96)?],twist,swing});
        }
        Ok(Definition{bodies,cones,parents:s.parents.clone(),names:s.names.clone(),bind:s.inverse_bind.iter().map(|m|Mat4::from_cols_array(m).inverse()).collect()})
    }

    /// Read the fixed/dynamic pairs and their mapper, not every coincident
    /// rigid body in an HK stream. Unsupported constraint models are left
    /// alone, never launched as unconstrained debris.
    fn suspended_prop(&self,s:&crate::skeleton::Skeleton)->Result<Vec<Object>> {
        use crate::prop_motion::{MassFrame,Attachment,DrivenJoint};
        let Some((&rag,_))=self.classes.iter().find(|(_,c)|c.as_str()=="hkaRagdollInstance") else{return Ok(vec![])};
        let (bodies,n)=self.array(rag+8)?; if n!=2 {return Ok(vec![])}
        let body=[self.ptr(bodies)?,self.ptr(bodies+4)?];
        let frame=|r:usize|->Result<Mat4> {Ok(Mat4::from_cols(self.vec3(r+0xf0)?.extend(0.),self.vec3(r+0x100)?.extend(0.),
            self.vec3(r+0x110)?.extend(0.),self.vec3(r+0x120)?.extend(1.)))};
        let Some(i)=body.iter().position(|&r|self.f32(r+428).is_ok_and(|f|f>0.)) else{return Ok(vec![])};
        let (r,f)=(body[i],body[1-i]); if self.f32(f+428)?!=0. {return Ok(vec![])}
        let (constraints,nc)=self.array(rag+0x14)?; if nc==0||nc>64{return Ok(vec![])}
        let mut attachments=vec![];
        for ci in 0..nc {
            let c=self.ptr(constraints+4*ci)?;let d=self.ptr(c+0xc)?;
            if self.classes.get(&d).map(String::as_str)!=Some("hkpStiffSpringConstraintData")
                || self.b.get(d+0x10..d+0x12)!=Some(&[0,3]) || self.b.get(d+0x40..d+0x42)!=Some(&[0,6]) {return Ok(vec![])}
            let (a,b)=(self.ptr(c+0x14)?,self.ptr(c+0x18)?);
            let (pa,pb)=match (a,b){(a,b) if a==r&&b==f=>(0x20,0x30),(a,b) if a==f&&b==r=>(0x30,0x20),_=>return Ok(vec![])};
            let rest=self.f32(d+0x44)?; ensure!(rest.is_finite()&&rest>0.,"invalid stiff spring length");
            attachments.push(Attachment{at:self.vec3(d+pa)?,fixed:frame(f)?.transform_point3(self.vec3(d+pb)?),rest});
        }
        // ragdoll bones → rigid-body indices, then FromRagdollMapping
        // (skeleton A = embedded ragdoll, B = external animation skeleton).
        let (indices,nj)=self.array(rag+0x20)?;
        let Some(rag_joint)=(0..nj).find(|j|self.u32(indices+4*j).ok()==Some(i as u32)) else{return Ok(vec![])};
        let embedded=self.ptr(rag+0x2c)?;
        let Some((&mapper,_))=self.classes.iter().find(|(m,c)|c.as_str()=="hkaSkeletonMapperData"&&self.pointers.get(&(**m))==Some(&embedded)) else{return Ok(vec![])};
        let (maps,nmap)=self.array(mapper+8)?;
        let Some(entry)=(0..nmap).map(|k|maps+64*k).find(|e|self.b.get(*e..e+2)==Some(&(rag_joint as u16).to_be_bytes()))else{return Ok(vec![])};
        let j=u16::from_be_bytes(self.b[entry+2..entry+4].try_into()?) as usize;
        let Some(name)=s.names.get(j)else{return Ok(vec![])};
        let bind=frame(r)?;
        let mass=MassFrame{convex:self.is_convex(self.ptr(r+0x10)?,0),bind,local_center:self.vec3(r+368)?,inverse_inertia:self.vec3(r+416)?,inverse_mass:self.f32(r+428)?};
        let mut triangles=vec![];self.shape(self.ptr(r+0x10)?,bind,&mut triangles,0)?;
        let joint_bind=Mat4::from_cols_array(&s.inverse_bind[j]).inverse();
        let parent_bind_inverse=s.parents[j].map_or(Mat4::IDENTITY,|p|Mat4::from_cols_array(&s.inverse_bind[p]));
        let moving=Object{joint:Some(j),motion_type:self.b.get(r+0xe8).copied(),mass_frame:Some(mass),
            render_joint:Some(DrivenJoint{name:name.clone(),joint_bind,parent_bind_inverse}),attachments,triangles,..Default::default()};
        let mut fixed=vec![];self.shape(self.ptr(f+0x10)?,frame(f)?,&mut fixed,0)?;
        Ok(vec![Object{triangles:fixed,..Default::default()},moving])
    }
    /// Triangles of shape `at` under `m`.
    fn shape(&self, at: usize, m: Mat4, out: &mut Vec<Triangle>, depth: usize) -> Result<()> {
        self.shape_leaves(at, m, out, depth, &mut |_| {})
    }

    fn shape_leaves(&self, at: usize, m: Mat4, out: &mut Vec<Triangle>, depth: usize,
        convex: &mut dyn FnMut(ConvexLeaf<'_>)) -> Result<()> {
        ensure!(depth < 16, "ND Havok shape depth");
        match self.classes.get(&at).map(String::as_str) {
            Some("hkpConvexTranslateShape") => self.shape_leaves(self.ptr(at+0x18)?,
                m * Mat4::from_translation(self.vec3(at+0x20)?),out,depth+1,convex)?,
            Some("hkpListShape") => {
                let (children, n) = self.array(at + 0x18)?;
                for i in 0..n {
                    self.shape_leaves(self.ptr(children + 16 * i)?, m, out, depth + 1, convex)?;
                }
            }
            Some("hkpMoppBvTreeShape") => self.shape_leaves(self.ptr(at + 0x34)?, m, out, depth + 1, convex)?,
            Some("hkpConvexVerticesShape") => {
                let (blocks, n) = self.array(at + 0x40)?;
                let count = self.u32(at + 0x4c)? as usize;
                let mut vertices = Vec::with_capacity(4 * n);
                for k in 0..n {
                    for j in 0..4 {
                        let b = blocks + 48 * k + 4 * j;
                        vertices.push(Vec3::new(self.f32(b)?, self.f32(b + 16)?, self.f32(b + 32)?));
                    }
                }
                vertices.truncate(count);
                let (planes, np) = self.array(at + 0x50)?;
                let planes = (0..np).map(|k| Ok((self.vec3(planes + 16 * k)?, self.f32(planes + 16 * k + 12)?))).collect::<Result<Vec<_>>>()?;
                let pat = self.u32(at + 8)?;
                let radius = self.f32(at + 0x10)?;
                // Sweep/overlap uses the shrunken core plus its spherical
                // margin, not the disconnected planes used by floor/ray queries.
                let start = out.len();
                for t in hull(&vertices, &planes, radius) {
                    out.push(Triangle { vertices: t.map(|v| m.transform_point3(v)), pat });
                }
                if pat & (PAT_PASS_THRU | PAT_WATER) == 0 {
                    convex(ConvexLeaf { points: &vertices, m, radius, pat, faces: start..out.len() });
                }
            }
            Some("hkpStorageExtendedMeshShape") => {
                let (subparts, n) = self.array(at + 0x94)?;
                let (storage, ns) = self.array(at + 0xc0)?;
                ensure!(ns >= n, "ND Havok mesh storage");
                for i in 0..n {
                    self.storage_subpart(subparts + 0x40 * i, self.ptr(storage + 4 * i)?, m, out)?;
                }
            }
            // `hkpBoxShape` half extents at +0x20 (no instance in the data).
            Some("hkpBoxShape") => {
                let h = self.vec3(at + 0x20)?;
                let vertices: Vec<Vec3> = (0..8).map(|i| Vec3::new(if i & 1 == 0 { -h.x } else { h.x }, if i & 2 == 0 { -h.y } else { h.y }, if i & 4 == 0 { -h.z } else { h.z })).collect();
                let planes = [(Vec3::X, -h.x), (-Vec3::X, -h.x), (Vec3::Y, -h.y), (-Vec3::Y, -h.y), (Vec3::Z, -h.z), (-Vec3::Z, -h.z)];
                let pat = self.u32(at + 8)?;
                for t in hull(&vertices, &planes, 0.) {
                    out.push(Triangle { vertices: t.map(|v| m.transform_point3(v)), pat });
                }
            }
            other => anyhow::bail!("ND Havok shape class {other:?}"),
        }
        ensure!(out.len() <= MAX_TRIANGLES, "ND collision triangle count");
        Ok(())
    }

    fn storage_subpart(&self, sub: usize, storage: usize, m: Mat4, out: &mut Vec<Triangle>) -> Result<()> {
        let triangles = self.u32(sub + 0x10)? as usize;
        let index_stride = self.u32(sub + 0x34)? as usize;
        let int16 = *self.b.get(sub + 0x38).context("ND Havok subpart")? == 1;
        let (vertices, nv) = self.array(storage + 0x08)?;
        let (i16s, _) = self.array(storage + 0x14)?;
        let (i32s, _) = self.array(storage + 0x20)?;
        let (indices8, n8) = self.array(storage + 0x2c)?;
        let (materials, nm) = self.array(storage + 0x38)?;
        let (indices16, n16) = self.array(storage + 0x44)?;
        let pats = (0..nm / 2).map(|k| self.u32(materials + 8 * k + 4)).collect::<Result<Vec<_>>>()?;
        let vertex = |k: usize| -> Result<Vec3> {
            ensure!(k < nv, "ND Havok vertex index");
            Ok(m.transform_point3(self.vec3(vertices + 16 * k)?))
        };
        for t in 0..triangles {
            let [a, b, c] = if int16 {
                let at = i16s + index_stride * t;
                [0, 2, 4].map(|o| u16::from_be_bytes([self.b.get(at + o).copied().unwrap_or(0), self.b.get(at + o + 1).copied().unwrap_or(0)]) as usize)
            } else {
                let at = i32s + index_stride * t;
                [0, 4, 8].map(|o| self.u32(at + o).unwrap_or(u32::MAX) as usize)
            };
            let k = if n8 > 0 {
                usize::from(*self.b.get(indices8 + t).context("ND Havok material index")?)
            } else if n16 > 0 {
                usize::from(u16::from_be_bytes([self.b[indices16 + 2 * t], self.b[indices16 + 2 * t + 1]]))
            } else {
                0
            };
            out.push(Triangle { vertices: [vertex(a)?, vertex(b)?, vertex(c)?], pat: pats.get(k).copied().unwrap_or(0) });
        }
        Ok(())
    }
}

/// Triangulate a convex hull. Havok stores the vertices shrunk by the
/// convex radius while the planes `n·v + d = 0` keep the surface: a vertex
/// lies on a face when `n·v + d = −radius`, and the face is pushed out by
/// the radius (rounded hull edges are not modelled).
fn hull(vertices: &[Vec3], planes: &[(Vec3, f32)], radius: f32) -> Vec<[Vec3; 3]> {
    let mut out = Vec::new();
    for &(n, d) in planes {
        let mut on: Vec<Vec3> = Vec::new();
        for v in vertices.iter().filter(|v| (n.dot(**v) + d + radius).abs() < 2e-3).map(|v| *v + n * radius) {
            if on.iter().all(|u| u.distance_squared(v) > 1e-10) {
                on.push(v);
            }
        }
        if on.len() < 3 {
            continue;
        }
        let c = on.iter().copied().sum::<Vec3>() / on.len() as f32;
        let u = n.cross(if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalize();
        let w = n.cross(u);
        on.sort_by(|a, b| (*a - c).dot(w).atan2((*a - c).dot(u)).total_cmp(&(*b - c).dot(w).atan2((*b - c).dot(u))));
        for k in 1..on.len() - 1 {
            out.push([on[0], on[k], on[k + 1]]);
        }
    }
    out
}

/// Runtime ARTGROUP+28/+30 link to their section headers, not independent
/// same-named directory records. Narrow one-art/one-collision admission.
pub(crate) fn single_foreground(p: &Loaded) -> bool {
    let one = |kind: &str| {
        let mut items = p.directory.items.iter().filter(|i| i.kind == kind);
        let offset = items.next()?.payload_offset as usize;
        items.next().is_none().then_some(offset)
    };
    let Some(group) = one("ARTGROUP_DATA") else { return false; };
    let owns = |field, kind| p.ptr(group + field).is_ok_and(|header| {
        header.checked_add(32).is_some_and(|offset| one(kind) == Some(offset))
    });
    owns(0x28, "FOREGROUND_SECTION") && owns(0x30, "COLLISION_DATA_FOREGROUND")
}

/// Actor outfits can own an explicit empty foreground collision descriptor.
/// Require the relocated ARTGROUP +0x30 link, not the absence of an item
/// with a particular directory type. The installed boarder outfits put
/// this same marker/count/table in PM_COLLECTION_2 "collision", not in
/// COLLISION_DATA_FOREGROUND. A nonempty or unrecognized package is unknown.
pub(crate) fn uc1_empty_foreground_descriptor(p: &Loaded) -> bool {
    let mut art = p.directory.items.iter().filter(|item| item.kind == "ARTGROUP_DATA");
    let Some(group) = art.next() else { return false; };
    if art.next().is_some() { return false; }
    let Ok(header) = p.ptr(group.payload_offset as usize + 0x30) else { return false; };
    let Some(payload) = header.checked_add(32) else { return false; };
    let mut item = p.directory.items.iter().filter(|i|
        i.payload_offset == payload as u64 && i.kind == "PM_COLLECTION_2" && i.name == "collision");
    item.next().is_some() && item.next().is_none()
        && !p.directory.items.iter().any(|i| i.kind == "COLLISION_DATA_FOREGROUND")
        && p.u32(payload).ok() == Some(0x1001)
        && p.u32(payload + 4).ok() == Some(0)
        && p.u32(payload + 8).ok() == Some(0)
        && p.ptr(payload + 8).is_err()
}

/// Prop collision objects of an art-group package in the art-group frame;
/// `bind` gives each joint's bind-pose transform.
pub fn prop_objects(p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>) -> Result<Vec<Object>> {
    prop_geometry(p, bind, &mut |_, _| {}, &mut |_, _| {})
}

/// The cached centre, core half extents and spherical margin of a
/// direct hkpConvexVerticesShape (original shape+1C → A0D5C4).
/// This is deliberately not a box around the tessellated triangles.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NavConvexBox {
    centre: Vec3,
    half_core: Vec3,
    radius: f32,
    pub(crate) bind: Mat4,
}

impl NavConvexBox {
    /// 3E2BA0 passes a zero extra tolerance. The radius is added once
    /// *after* projecting the three half extents onto each output axis.
    pub(crate) fn in_frame(self, pose: Mat4) -> Option<(Vec3, Vec3)> {
        if !pose.is_finite() { return None; }
        let x = pose.x_axis.truncate();
        let y = pose.y_axis.truncate();
        let z = pose.z_axis.truncate();
        // Havok receives a rigid quaternion, not a scale/shear matrix.
        // Tolerance admits only floating-point composition error.
        if (x.length_squared() - 1.).abs() > 1e-5 || (y.length_squared() - 1.).abs() > 1e-5
            || (z.length_squared() - 1.).abs() > 1e-5 || x.dot(y).abs() > 1e-5
            || x.dot(z).abs() > 1e-5 || y.dot(z).abs() > 1e-5 || x.cross(y).dot(z) <= 0.
            || pose.x_axis.w != 0. || pose.y_axis.w != 0. || pose.z_axis.w != 0.
            || pose.w_axis.w != 1.
        { return None; }
        let centre = pose.transform_point3(self.centre);
        let half = (x * self.half_core.x).abs() + (y * self.half_core.y).abs()
            + (z * self.half_core.z).abs() + Vec3::splat(self.radius);
        let bounds = (centre - half, centre + half);
        (bounds.0.is_finite() && bounds.1.is_finite()).then_some(bounds)
    }
}

pub(crate) struct ConvexLeaf<'a> {
    pub points: &'a [Vec3],
    pub m: Mat4,
    pub radius: f32,
    pub pat: u32,
    pub faces: std::ops::Range<usize>,
}

/// Local triangle data in the retail UC1 foreground piece table. Native
/// 0x11a058/0x11a080 reads the table at header+8 and size at +4;
/// 0x119b6c..0x119b78 reads each piece's shape at +4 and type at +0.
/// The first piece word selects the original joint (0x11a0b0/0x11a1c0).
/// No Havok packfile participates. Runtime locator/solver setup is a
/// separate path; these records alone do not publish any collider.
#[derive(Debug)]
pub(crate) struct Uc1PropPiece {
    pub joint: usize,
    pub placement: Mat4,
    pub shape_offset: Mat4,
    pub triangles: Vec<Triangle>,
}

pub(crate) fn uc1_foreground_pieces(p: &Loaded) -> Result<Vec<Uc1PropPiece>> {
    uc1_pieces_from_records(p,p.directory.items.iter().filter(|i|i.kind=="COLLISION_DATA_FOREGROUND")
        .map(|i|i.payload_offset as usize))
}

/// Calendar's explosive prop has no joint attachments in its default
/// 0x1001 descriptor. The art table separately names a bare COL2 shape
/// `col`. Expose its authored faces for validation, not an inferred
/// default runtime receiver or a replacement for the empty skin.
pub(crate) fn uc1_calendar_barrel_named_col(p:&Loaded)->Result<Vec<Triangle>>{
    let mut groups=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA"
        && i.name==crate::uc1_temple_scaffold::calendar_props::ART);
    let root=groups.next().context("original Calendar barrel art group")?.payload_offset as usize;
    ensure!(groups.next().is_none(), "ambiguous Calendar barrel art group");
    let empty=p.ptr(root+0x30)?+32;
    ensure!(p.u32(empty)?==0x1001 && p.u32(empty+4)?==0 && p.u32(empty+8)?==0,
        "Calendar barrel has no default skinned foreground");
    ensure!(p.u32(root+0xc4)?==crate::dc::sid("col") && p.ptr(root+0xc8)?==root+0x40,"barrel named col owner");
    let at=p.ptr(root+0x40)?+32;
    ensure!(p.directory.items.iter().filter(|i|i.kind=="COLLISION_DATA_FOREGROUND").map(|i|i.payload_offset as usize).eq([at])
        && p.u32(at+0x4c)?==18 && p.u32(at+0x50)?==32,"Calendar barrel standalone COL2 bounds");
    uc1_type2_triangles(p,at,&mut 0)
}

/// These two Temple cart art groups both use ARTGROUP+0x30 for their
/// initial joint body. The crushed variant has an independent type-3
/// terminal descriptor; deliberately don't feed it to the skin reader.
pub(crate) fn uc1_temple_cart_initial_shapes(p:&Loaded,part:crate::uc1_temple_props::CartPart)->Result<Vec<Uc1PropPiece>>{
    let mut groups=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA" && i.name==part.art());
    let group=groups.next().context("stock Temple cart art group")?;
    ensure!(groups.next().is_none(),"ambiguous Temple cart art group");
    let at=p.ptr(group.payload_offset as usize+0x30)?+32;
    ensure!(p.directory.items.iter().any(|i|i.kind=="COLLISION_DATA_FOREGROUND"&&i.payload_offset as usize==at),
        "cart body is not the original foreground descriptor");
    let out=uc1_pieces_from_records(p,[at])?;
    ensure!(out.len()==1,"stock Temple cart single initial joint body");
    Ok(out)
}

pub(crate) fn uc1_temple_cart_terminal_shapes(p:&Loaded)->Result<Vec<Object>>{
    let group=p.directory.items.iter().find(|i|i.kind=="ARTGROUP_DATA"&&i.name=="temple-spanish-cart-crush")
        .context("stock crushed cart art group")?;
    let root=group.payload_offset as usize;
    ensure!(p.u32(root+0x104)?==crate::dc::sid("col_end"),"stock crushed cart col_end key");
    let record=p.ptr(root+0x108)?;
    ensure!(record==root+0x48,"stock crushed cart col_end record");
    let at=p.ptr(record)?+32;
    ensure!(p.directory.items.iter().any(|i|i.kind=="COLLISION_DATA_FOREGROUND"&&i.payload_offset as usize==at)
        && p.u32(at)?==3 && p.u32(at+0x60)?==2,"two independent stock cart terminal bodies");
    let composite=uc1_shape_locator(p,at+0x64)?.inverse();
    let table=p.ptr(at+0x54)?;
    let mut total=0;
    (0..2).map(|i|{
        let row=table+i*0x48;
        let shape=p.ptr(row)?;
        let frame=composite*uc1_shape_locator(p,row+0x28)?;
        let triangles=uc1_type2_triangles(p,shape,&mut total)?;
        Ok(Object{triangles:triangles.into_iter().map(|tri|Triangle{
            vertices:tri.vertices.map(|v|frame.transform_point3(v)),pat:tri.pat,
        }).collect(),..Default::default()})
    }).collect()
}

/// ARTGROUP+0x30 owns the idle physical object. The separately keyed
/// `col_end` section is not a 0x1001 record and is not parsed as idle.
pub(crate) fn uc1_temple_statue_idle_pieces(p:&Loaded)->Result<Vec<Uc1PropPiece>>{
    let mut items=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA");
    let group=items.next().context("stock Temple statue art group")?;
    ensure!(items.next().is_none(),"ambiguous Temple statue art group");
    let at=p.ptr(group.payload_offset as usize+0x30)?+32;
    ensure!(p.directory.items.iter().any(|i|i.kind=="COLLISION_DATA_FOREGROUND" && i.payload_offset as usize==at),
        "stock Temple statue collision owner");
    let pieces=uc1_pieces_from_records(p,[at])?;
    ensure!(pieces.iter().map(|piece|piece.joint).eq([1,0]),"stock Temple statue collision joints");
    Ok(pieces)
}

fn uc1_pieces_from_records(p:&Loaded,records:impl IntoIterator<Item=usize>)->Result<Vec<Uc1PropPiece>>{
    let mut out = Vec::new();
    let mut total = 0usize;
    for at in records {
        ensure!(p.u32(at)? == 0x1001, "UC1 foreground marker");
        let count = p.u32(at + 4)? as usize;
        ensure!(count <= 4096, "UC1 foreground piece count");
        if count == 0 { continue; }
        let entries = p.ptr(at + 8)?;
        for i in 0..count {
            let row = p.ptr(entries + 4 * i)?;
            let joint = p.u32(row)? as usize;
            let shape = p.ptr(row + 4)?;
            let placement = uc1_shape_locator(p,row + 8)?;
            let shape_offset = uc1_shape_locator(p,shape + 0xc0)?;
            let triangles=uc1_type2_triangles(p,shape,&mut total)?;
            out.push(Uc1PropPiece { joint, placement, shape_offset, triangles });
        }
    }
    Ok(out)
}

fn uc1_shape_point(p:&Loaded, at:usize)->Result<Vec3>{
    let out=Vec3::new(p.f32(at)?,p.f32(at+4)?,p.f32(at+8)?);
    ensure!(out.is_finite(),"invalid UC1 foreground vector");
    Ok(out)
}

fn uc1_shape_locator(p:&Loaded,at:usize)->Result<Mat4>{
    let q=glam::Quat::from_xyzw(p.f32(at+16)?,p.f32(at+20)?,p.f32(at+24)?,p.f32(at+28)?);
    ensure!(q.is_finite() && (q.length_squared()-1.).abs()<0.001,"invalid UC1 foreground rotation");
    Ok(Mat4::from_rotation_translation(q.normalize(),uc1_shape_point(p,at)?))
}

fn uc1_type2_triangles(p:&Loaded,shape:usize,total:&mut usize)->Result<Vec<Triangle>>{
    ensure!(p.u32(shape)? == 2 && p.data.get(p.ptr(shape + 0x9c)?) == Some(&5),
        "unsupported UC1 foreground shape type or native acceleration format");
    let nv = p.u32(shape + 0x4c)? as usize;
    let nt = p.u32(shape + 0x50)? as usize;
    ensure!((4..=65536).contains(&nv) && (4..=65536).contains(&nt), "UC1 foreground table size");
    *total += nt;
    ensure!(*total <= MAX_TRIANGLES, "UC1 foreground total triangle count");
    let point_table = p.ptr(shape + 0x60)?;
    let plane_table = p.ptr(shape + 0x68)?;
    let triangle_table = p.ptr(shape + 0x70)?;
    let material_table = p.ptr(shape + 0x74)?;
    let verts = (0..nv).map(|i| uc1_shape_point(p,point_table + 12 * i)).collect::<Result<Vec<_>>>()?;
    let mut triangles = Vec::with_capacity(nt);
    for i in 0..nt {
        let vert = |k: usize| -> Result<Vec3> {
            verts.get(p.u16(triangle_table + 18 * i + 2 * k)? as usize)
                .copied().context("bad UC1 foreground triangle index")
        };
        let [a, b, c] = [vert(0)?, vert(1)?, vert(2)?];
        // Independently authored planes attest point frame and index order.
        let plane = plane_table + 16 * i;
        let normal = uc1_shape_point(p,plane)?;
        let d = p.f32(plane + 12)?;
        ensure!(d.is_finite() && (normal.length_squared() - 1.).abs() < 0.005
            && (b - a).cross(c - a).normalize_or_zero().dot(normal) > 0.99
            && [a, b, c].iter().all(|&v| (normal.dot(v) + d).abs() < 0.005),
            "UC1 foreground triangles disagree with their authored planes");
        triangles.push(Triangle { vertices: [a,b,c], pat: p.u32(material_table + 4 * i)? });
    }
    Ok(triangles)
}

/// Source receipt for the only currently qualified UC1 dynamic plate.
/// The CPU sphere job uses the quantized mode-5 mesh, not the separate
/// float triangle and plane arrays. These bounds are in COL2 local
/// space; a live joint/registration still has to supply its frame.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct Uc1DivePlateMode5 {
    pub(crate) placement: Mat4,
    pub(crate) shape_offset: Mat4,
    pub(crate) min_q11: Vec3,
    pub(crate) max_q11: Vec3,
    pub(crate) packet_pat: u16,
}

/// Mode-5 positive contact with the finite upper near corner.
/// This is an independently verified geometric kernel subset, not
/// a row score, whole-candidate iteration, or a reduced fraction.
/// The caller must supply the original prepared shape-local vector.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
pub(crate) struct Uc1DivePlateCorner {
    pub(crate) clip_distance:f32,
    pub(crate) normal_q15:[i16;3],
    pub(crate) local_point_offset:Vec3,
}

#[allow(dead_code)]
impl Uc1DivePlateMode5 {
    /// The Q11 packet is one authored axis-aligned box in its owned
    /// shape frame. Axis intervals lower-bound the distance of the
    /// *entire* segment to that box. Two distinct axes can exclude the
    /// staged proper collision even when every separate AABB overlaps.
    pub(crate) fn outside_world_staging(self,start:Vec3,delta:Vec3,radius:f32)->bool {
        if self.packet_pat!=0x17 || radius!=0.5 || !start.is_finite() || !delta.is_finite()
        {return false;}
        let p=start.as_dvec3();
        let end=p+delta.as_dvec3();
        let lo=p.min(end);
        let hi=p.max(end);
        let gap=(self.min_q11.as_dvec3()-hi).max(lo-self.max_q11.as_dvec3())
            .max(glam::DVec3::ZERO);
        // Native stage +.01 and a separate rounding fence. Never
        // use this as the radius of an accepted physical hit.
        gap.length()>f64::from(radius)+0.0101
    }

    /// A subsequent residual remains in the same outward corner cone.
    /// Under the same native f32 projection the discriminant is
    /// strictly negative by at least two rounded squared-radius ulps.
    /// Do not treat an exact tangent, a spherical hit, a different
    /// closest feature, or a non-rigid frame as a clear packet.
    pub(crate) fn corner_retry_clears(self,start:Vec3,axis:Vec3,distance:f32)->bool {
        if self.packet_pat!=0x17 || !start.is_finite() || !axis.is_finite()
            || !distance.is_finite() || distance<=0.
            || (axis.length_squared()-1.).abs()>1e-5
        {return false;}
        let corner=Vec3::new(self.min_q11.x,self.max_q11.y,self.min_q11.z);
        let inside=|p:Vec3|p.x<corner.x && p.y>corner.y && p.z<corner.z;
        let end=axis.mul_add(Vec3::splat(distance),start);
        if !inside(start) || !inside(end) {return false;}
        let q=corner-start;
        let along=q.x.mul_add(axis.x,q.y.mul_add(axis.y,q.z*axis.z)).clamp(0.,distance);
        let residual=(-axis).mul_add(Vec3::splat(along),q);
        let square=residual.x.mul_add(residual.x,
            residual.y.mul_add(residual.y,residual.z*residual.z));
        // Two ULPs on the external side, not a relaxed score threshold.
        square>=f32::from_bits(0x3e80_0002)
    }

    /// 786 selection can only shorten the primary travel at the first
    /// admitted result. Conservatively exclude the full mode-5 staging
    /// radius up to the earlier proven deck hit, not the whole downward
    /// query. This bounds a competing shape rather than deleting it.
    pub(crate) fn primary_prefix_clear(self,from:Vec3,to:Vec3,radius:f32)->bool {
        if !from.is_finite() || !to.is_finite() || radius!=0.1
            || from.x!=to.x || from.z!=to.z || from.y<to.y || to.y<=self.max_q11.y
        {return false;}
        let q=to.as_dvec3();
        let nearest=q.clamp(self.min_q11.as_dvec3(),self.max_q11.as_dvec3());
        q.distance(nearest)>f64::from(radius)+0.01025
    }

    pub(crate) fn near_upper_corner(
        self, start:Vec3, axis:Vec3, distance:f32,
    )->Option<Uc1DivePlateCorner> {
        if self.packet_pat!=0x17 || !start.is_finite() || !axis.is_finite()
            || !distance.is_finite() || distance<=0. || axis.y!=0.
            || (axis.length_squared()-1.).abs()>1e-5 || axis.x<=0. || axis.z>=0.
            || start.y<=self.max_q11.y || start.x>=self.min_q11.x
            || start.z<=self.min_q11.z || start.z>=self.max_q11.z
        {return None;}
        let closest=Vec3::new(self.min_q11.x,self.max_q11.y,self.min_q11.z);
        let exit=(closest.z-start.z)/axis.z;
        let end=axis.mul_add(Vec3::splat(distance),start);
        if exit<=0. || distance<=exit || end.x>=closest.x || end.z>=closest.z {
            return None;
        }
        // The XY edge was the nearest competing feature before leaving
        // its Z interval. Its distance decreases across that time.
        // If it might have physically touched first, do not claim a
        // corner winner. The separate setup has .51 broadphase staging.
        let xgap=closest.x-axis.x.mul_add(exit,start.x);
        let ygap=start.y-closest.y;
        if xgap*xgap+ygap*ygap<=0.25 {return None;}
        let dot=|a:Vec3,b:Vec3|(a.x*b.x+a.y*b.y)+a.z*b.z;
        let toward=closest-start;
        // This bound branch has zero Y lane; the remaining products
        // retain the native fused accumulation order.
        let along=toward.x.mul_add(axis.x,toward.z*axis.z);
        let perpendicular=(-axis).mul_add(Vec3::splat(along),toward);
        // The original unpadded-radius squared minus the projected
        // closest-point squared, not |toward|² − dot² in a new order.
        let squared=perpendicular.x.mul_add(perpendicular.x,
            perpendicular.y.mul_add(perpendicular.y,perpendicular.z*perpendicular.z));
        let disc=0.25-squared;
        if !disc.is_finite() || disc<=f32::MIN_POSITIVE {return None;}
        let seed=1./disc.sqrt();
        let refined=(-(seed*seed)).mul_add(disc,1.).mul_add(seed*0.5,seed);
        let travel=along-disc*refined;
        if !travel.is_finite() || travel<=exit || travel>=distance {return None;}
        let center=axis.mul_add(Vec3::splat(travel),start);
        let offset=closest-center;
        if offset.x<=0. || offset.y>=0. || offset.z<=0.
            || dot(-offset,axis)>=0.
        {return None;}
        let native=offset.to_array().map(|v|((-v)*65536.).clamp(-32768.,32767.) as i16);
        Some(Uc1DivePlateCorner {clip_distance:travel,normal_q15:native,local_point_offset:offset})
    }
}

#[allow(dead_code)]
pub(crate) fn uc1_dive_plate_mode5(p:&Loaded)->Result<Uc1DivePlateMode5> {
    let mut records=p.directory.items.iter().filter(|i|i.kind=="COLLISION_DATA_FOREGROUND");
    let at=records.next().context("groundplate collision source")?.payload_offset as usize;
    ensure!(records.next().is_none() && p.u32(at)?==0x1001 && p.u32(at+4)?==1,
        "unqualified original groundplate collision owner");
    let row=p.ptr(p.ptr(at+8)?)?;
    let shape=p.ptr(row+4)?;
    ensure!(p.u32(row)?==1 && p.u32(shape)?==2
        && p.u32(shape+0x4c)?==8 && p.u32(shape+0x50)?==12,"unqualified groundplate shape");
    let materials=p.ptr(shape+0x74)?;
    for key in 0..12 {
        ensure!(p.u32(materials+key*4)?==0x0800_0017,"groundplate float material mismatch");
    }
    let source=p.ptr(shape+0x6c)?;
    let accel=p.ptr(shape+0x9c)?;
    let group=p.ptr(source+8)?;
    let packets=p.ptr(source+12)?;
    // PPU 567A48–D4 admits acceleration byte 5 and requires the same
    // packet pointer immediately after the rounded group-size payload.
    ensure!(p.u32(source)?==16 && p.u32(source+4)?==1 && p.u32(group+12)?==16
        && p.ptr(group+28)?==packets && packets.checked_add(2*160)==Some(accel)
        && p.data.get(accel)==Some(&5),"groundplate mode-5 packet ownership");
    let min_q11=uc1_shape_point(p,group)?;
    let max_q11=uc1_shape_point(p,group+16)?;
    ensure!(min_q11.cmplt(max_q11).all()
        && min_q11.to_array().into_iter().chain(max_q11.to_array()).all(|v|(v*2048.).fract()==0.),
        "invalid groundplate packet rectangle");
    let mut first_rows=[[Vec3::ZERO;3];12];
    let mut plane_count=[0u8;6];
    for i in 0..16 {
        let lane=packets+(i/8)*160+2*(i%8);
        ensure!(p.u16(lane+144)?==0x17,"groundplate packed PAT mismatch");
        let decode=|base:usize,signed:bool| -> Result<Vec3> {
            let read=|i:usize| -> Result<f32> {
                let word=p.u16(lane+base+i*16)?;
                Ok(if signed {f32::from(word as i16)} else {f32::from(word)} / 2048.)
            };
            Ok(Vec3::new(read(0)?,read(1)?,read(2)?))
        };
        let a=min_q11+decode(0,false)?;
        let verts=[a,a+decode(48,true)?,a+decode(96,true)?];
        ensure!(verts.into_iter().all(|v|(0..3).all(|axis|
            v[axis]==min_q11[axis] || v[axis]==max_q11[axis])),"mode-5 vertex outside exact box");
        if i>=12 {
            ensure!(verts==first_rows[11],"groundplate padded-lane order mismatch");
            continue;
        }
        ensure!(!first_rows[..i].contains(&verts),"groundplate source triangle duplicates");
        first_rows[i]=verts;
        let [a,b,c]=verts;
        let normal=(b-a).cross(c-a).normalize_or_zero();
        let face=(0..3).find_map(|axis| {
            if normal[axis]==1. && a[axis]==max_q11[axis] {Some(axis*2+1)}
            else if normal[axis]==-1. && a[axis]==min_q11[axis] {Some(axis*2)}
            else {None}
        }).context("groundplate oriented native plane")?;
        plane_count[face]+=1;
    }
    ensure!(plane_count==[2;6],"groundplate wall coverage");
    Ok(Uc1DivePlateMode5 {placement:uc1_shape_locator(p,row+8)?,
        shape_offset:uc1_shape_locator(p,shape+0xc0)?,min_q11,max_q11,packet_pat:0x17})
}

/// Temple 1 scaffold's idle joint descriptor and exact named terminal
/// shape. The key is `col-end` in this ARTGROUP, not the cart's col_end.
/// Original replacement 11AA80/11AE08 multiplies the published object
/// frame by inverse(COL2+0xc0), without any skeleton joint input.
pub(crate) fn uc1_temple_scaffold_shapes(p:&Loaded)->Result<(Vec<Uc1PropPiece>,Object)> {
    use crate::{dc::sid,uc1_temple_scaffold::ART};
    let mut groups=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA" && i.name==ART);
    let root=groups.next().context("stock Temple 1 scaffold art")?.payload_offset as usize;
    ensure!(groups.next().is_none(),"ambiguous Temple 1 scaffold art");
    let member=|at|->Result<usize>{
        let address=p.ptr(at)?+32;
        ensure!(p.directory.items.iter().any(|i|i.kind=="COLLISION_DATA_FOREGROUND"
            && i.payload_offset as usize==address),"stock scaffold foreground record");
        Ok(address)
    };
    ensure!(p.u32(root+0xec)?==sid("col-end") && p.ptr(root+0xf0)?==root+0x48,
        "stock Temple scaffold col-end art-key binding");
    let idle=uc1_pieces_from_records(p,[member(root+0x30)?])?;
    ensure!(idle.len()==1,"stock Temple scaffold idle body count");
    let final_shape=member(root+0x48)?;
    let frame=uc1_shape_locator(p,final_shape+0xc0)?.inverse();
    let triangles=uc1_type2_triangles(p,final_shape,&mut 0)?.into_iter().map(|tri|Triangle {
        vertices:tri.vertices.map(|v|frame.transform_point3(v)),pat:tri.pat,
    }).collect();
    Ok((idle,Object{triangles,..Default::default()}))
}

/// The statue's named `col_end`: StateObject 1b2f40→11aa80 resolves
/// the key in this specific ARTGROUP and selects type 3. 11b2c4..11b3d8
/// makes four independent bodies from the inverse composite locator and
/// the 0x48-byte child placements. They are not skin-joint shapes.
pub(crate) fn uc1_temple_statue_end_shapes(p:&Loaded)->Result<Vec<Object>>{
    let group=p.directory.items.iter().find(|i|i.kind=="ARTGROUP_DATA" && i.name=="temple-entrance-expose")
        .context("stock Temple statue named art group")?;
    let root=group.payload_offset as usize;
    // Linked ARTGROUP hash row (+0xe4); pointer gives its record and
    // that specifically points to a COL3 directory header.
    ensure!(p.u32(root+0xe4)?==crate::dc::sid("col_end"),"Temple statue completed collision key");
    let record=p.ptr(root+0xe8)?;
    ensure!(record==root+0x40,"Temple statue completed collision record");
    let at=p.ptr(record)?+32;
    ensure!(p.directory.items.iter().any(|i|i.kind=="COLLISION_DATA_FOREGROUND" && i.payload_offset as usize==at)
        && p.u32(at)?==3 && p.u32(at+0x60)?==4,"Temple statue type-3 collision owner");
    let base=uc1_shape_locator(p,at+0x64)?.inverse();
    ensure!(base==Mat4::IDENTITY,"unexpected Temple statue composite pivot");
    let mut total=0;
    let table=p.ptr(at+0x54)?;
    let mut out=Vec::new();
    for i in 0..4{
        let row=table+0x48*i;
        let shape=p.ptr(row)?;
        // 5382e8 copies the supplied child locator as the new body's
        // live pose. Do not apply the shape's stored offset a second time.
        let frame=base*uc1_shape_locator(p,row+0x28)?;
        ensure!(frame==uc1_shape_locator(p,shape+0xc0)?,"Temple statue type-3 child pivot");
        let triangles=uc1_type2_triangles(p,shape,&mut total)?;
        ensure!(triangles.len()==12,"Temple statue type-3 child geometry");
        out.push(Object{triangles:triangles.into_iter().map(|tri|Triangle{
            vertices:tri.vertices.map(|v|frame.transform_point3(v)),pat:tri.pat,
        }).collect(),..Default::default()});
    }
    Ok(out)
}

/// Temple Calendar's giant pillar. The initial eight tag/joint groups
/// remain separate from the named ten-piece static COL3 result. The
/// native 11b2c4/11b3d8 path consumes the supplied child locator, then
/// applies the composite inverse only once.
pub(crate) fn uc1_temple_calendar_pillar_shapes(p:&Loaded)->Result<(Vec<Uc1PropPiece>,Vec<Object>)>{
    use crate::{dc::sid,uc1_temple_scaffold::calendar_pillar::ART};
    let mut groups=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA" && i.name==ART);
    let root=groups.next().context("stock Calendar pillar artgroup")?.payload_offset as usize;
    ensure!(groups.next().is_none(),"ambiguous Calendar pillar artgroup");
    let member=|at|->Result<usize>{
        let address=p.ptr(at)?+32;
        ensure!(p.directory.items.iter().any(|i|i.kind=="COLLISION_DATA_FOREGROUND"
            && i.payload_offset as usize==address),"missing Calendar pillar collision record");
        Ok(address)
    };
    let idle=uc1_pieces_from_records(p,[member(root+0x30)?])?;
    ensure!(idle.iter().map(|p|(p.joint,p.triangles.len()))
        .eq([(2,24),(6,24),(0,20),(0,26),(0,18),(0,18),(0,18),(0,44)]),
        "stock Calendar pillar foreground table");
    ensure!(p.u32(root+0x104)?==sid("col_end") && p.ptr(root+0x108)?==root+0x48,
        "stock Calendar pillar col_end key");
    let at=member(root+0x48)?;
    ensure!(p.u32(at)?==3 && p.u32(at+0x60)?==10,"stock Calendar pillar composite count");
    let base=uc1_shape_locator(p,at+0x64)?.inverse();
    ensure!(base==Mat4::IDENTITY,"stock Calendar pillar composite pivot");
    let table=p.ptr(at+0x54)?;
    let mut out=Vec::new();
    let mut total=0;
    for (i,expected) in [28,30,46,30,26,20,26,44,82,16].into_iter().enumerate(){
        let row=table+0x48*i;
        let shape=p.ptr(row)?;
        let frame=base*uc1_shape_locator(p,row+0x28)?;
        ensure!(frame==uc1_shape_locator(p,shape+0xc0)?,"stock Calendar pillar child pivot {i}");
        let faces=uc1_type2_triangles(p,shape,&mut total)?;
        ensure!(faces.len()==expected,"stock Calendar pillar child {i} face count");
        out.push(Object{triangles:faces.into_iter().map(|triangle|Triangle{
            vertices:triangle.vertices.map(|v|frame.transform_point3(v)),pat:triangle.pat,
        }).collect(),..Default::default()});
    }
    Ok((idle,out))
}

/// Also visit each original convex leaf with its rigid-group index.
/// Do not change the public triangle order or duplicate the packfile walk.
pub(crate) fn prop_geometry(
    p: &Loaded,
    bind: &dyn Fn(usize) -> Option<Mat4>,
    convex: &mut dyn FnMut(usize, ConvexLeaf<'_>),
    nav_box: &mut dyn FnMut(usize, NavConvexBox),
) -> Result<Vec<Object>> {
    let mut out = Vec::new();
    for item in p.directory.items.iter().filter(|i| i.kind == "COLLISION_DATA_FOREGROUND") {
        let at = item.payload_offset as usize;
        ensure!(p.u32(at)? == 0x1001, "ND foreground collision marker");
        let n = p.u32(at + 4)?;
        ensure!(n <= 4096, "ND collision entry count");
        let entries = if n == 0 { 0 } else { p.ptr(at + 8)? };
        for i in 0..n as usize {
            let e = p.ptr(entries + 4 * i)?;
            let joint = usize::try_from(p.u32(e + 0x20)? as i32).ok();
            let joint_bind = joint.and_then(bind);
            let m = joint_bind.unwrap_or(Mat4::IDENTITY);
            let wrapper = p.ptr(e + 0x28)?;
            let header = p.u32(wrapper + 4)? != 0;
            let havok = Packfile::read(&p.data, wrapper + if header { 0x20 } else { 0x10 })?;
            ensure!(havok.classes.get(&havok.root).map(String::as_str) == Some("hkpRigidBody"), "ND collision root is not a rigid body");
            // Rigid-body transform: rotation columns at +0xf0, translation +0x120.
            let r = havok.root;
            let col = |k: usize| havok.vec3(r + 0xf0 + 16 * k);
            let body = Mat4::from_cols(col(0)?.extend(0.), col(1)?.extend(0.), col(2)?.extend(0.), havok.vec3(r + 0x120)?.extend(1.));
            let mut triangles = Vec::new();
            let shape = havok.ptr(r + 0x10)?;
            havok.shape_leaves(shape, m * body, &mut triangles, 0,
                &mut |leaf| convex(out.len(), leaf))?;
            // 3E76F4 selects the foreground descriptor and A7DC4's live
            // joint. The installed narrow case has fixed, direct convex
            // bodies and no additional cooked-body local transform.
            if let Some(bind) = joint_bind
                && body == Mat4::IDENTITY && havok.b.get(r + 0xe8) == Some(&6)
                && havok.classes.get(&shape).is_some_and(|c| c == "hkpConvexVerticesShape")
            {
                let centre = havok.vec3(shape + 0x30)?;
                let half_core = havok.vec3(shape + 0x20)?;
                let radius = havok.f32(shape + 0x10)?;
                if centre.is_finite() && half_core.is_finite() && half_core.min_element() > 0.
                    && radius.is_finite() && radius >= 0.
                {
                    nav_box(out.len(), NavConvexBox { centre, half_core, radius, bind });
                }
            }
            let features = match header.then(|| p.ptr(wrapper + 0x10).ok()).flatten() {
                Some(db) => feature_db(p, db)?.transformed(m),
                None => FeatureDb::default(),
            };
            let mass=crate::prop_motion::MassFrame {
                convex:havok.is_convex(havok.ptr(r+0x10)?,0),bind:m*body, local_center:havok.vec3(r+368)?, inverse_inertia:havok.vec3(r+416)?, inverse_mass:havok.f32(r+428)?,
            };
            out.push(Object { attachments:vec![],render_joint:None,mass_frame: Some(mass), motion_type:Some(*havok.b.get(r+0xe8).context("Havok body motion type")?), joint, triangles, features });
        }
    }
    // Ragdoll-body props store their Havok pack in JOINT_HIERARCHY,
    // not COLLISION_DATA_FOREGROUND. Keep complex character articulation
    // separate from the fixed/dynamic prop path.
    if out.is_empty() {
        for sk in p.directory.items.iter().filter(|i| i.kind=="JOINT_HIERARCHY") {
            let at=sk.payload_offset as usize;
            let Ok(aux)=p.ptr(at+0x18) else{continue};
            let Ok(wrapper)=p.ptr(aux+0x4c) else{continue};
            if p.data.get(wrapper+16..wrapper+24)!=Some(&[0x57,0xe0,0xe0,0x57,0x10,0xc0,0xc0,0x10]) {continue}
            let hk=Packfile::read(&p.data,wrapper+16)?;
            let skeleton=crate::skeleton::read(p,at)?;
            out.extend(hk.suspended_prop(&skeleton)?);
        }
    }
    Ok(out)
}

#[derive(Clone, Copy)]
pub(crate) enum Uc3KeyframedBox {
    LondonBlocker,
    DocksBridge,
    DocksWinchBlocker,
}

/// Exact HK2010 convex shared by the mounted London scripted blockers and
/// Docks bridge -48. The 2010 convex's plane array is not the UC2 +0x50 array.
pub(crate) fn uc3_keyframed_box_geometry(
    p: &Loaded,
    bind: &dyn Fn(usize) -> Option<Mat4>,
    convex: &mut dyn FnMut(usize, ConvexLeaf<'_>),
    profile: Uc3KeyframedBox,
) -> Result<Vec<Object>> {
    let bridge = matches!(profile, Uc3KeyframedBox::DocksBridge);
    let winch = matches!(profile, Uc3KeyframedBox::DocksWinchBlocker);
    let unique = |kind: &str| -> Result<usize> {
        let mut items = p.directory.items.iter().filter(|i| i.kind == kind);
        let at = items.next().with_context(|| format!("London {kind}"))?.payload_offset as usize;
        ensure!(items.next().is_none(), "ambiguous London {kind}");
        Ok(at)
    };
    let art = unique("ARTGROUP_DATA")?;
    let at = unique("COLLISION_DATA_FOREGROUND")?;
    ensure!(p.ptr(art + 0x28)? + 32 == unique("FOREGROUND_SECTION_2")?
        && p.ptr(art + 0x30)? + 32 == at && p.u32(at)? == 0x1004 && p.u32(at + 4)? == 1,
        "London blocker foreground owner");
    let entry = p.ptr(p.ptr(at + 8)?)?;
    let local = [0, 0, 0, 0x3f80_0000, 0, 0, 0, 0x3f80_0000];
    for (i, expected) in local.into_iter().enumerate() {
        ensure!(p.u32(entry + 4 * i)? == expected, "London blocker local frame");
    }
    let joint = usize::try_from(p.u32(entry + 0x20)?)?;
    let frame = bind(joint).filter(|m|m.is_finite()).context("London blocker bind joint")?;
    let wrapper = p.ptr(entry + 0x28)?;
    if bridge {
        ensure!(joint == 9 && p.u32(wrapper + 4)? == 3 && p.ptr(wrapper + 0x24).is_err(),
            "Docks bridge must own its original embedded joint-9 shape");
    }
    if winch {
        ensure!(joint == 1 && p.u32(wrapper + 4)? == 3 && p.ptr(wrapper + 0x24).is_err(),
            "Docks temporary blocker stock joint and embedded convex");
    }
    let base = wrapper + 0x30;
    ensure!(p.data.get(base + 40..base + 54) == Some(b"hk_2010.2.0-r1"), "London blocker Havok profile");
    let hk = Packfile::read(&p.data, base)?;
    let r = hk.root;
    ensure!(hk.classes.get(&r).is_some_and(|name| name=="hkpRigidBody")
        && hk.b.get(r + 0xe8) == Some(&4), "London original keyframed rigid body");
    // The actual package stores the body-local rigid transform; these
    // four registrations use it only in its authored identity state.
    for (i, want) in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO].into_iter().enumerate() {
        ensure!(hk.vec3(r + 0xf0 + i * 0x10)? == want, "London blocker body frame");
    }
    let shape = hk.ptr(r + 0x10)?;
    ensure!(hk.classes.get(&shape).is_some_and(|name| name=="hkpConvexVerticesShape"), "London convex shape");
    let (blocks, count) = hk.array(shape + 0x40)?;
    let (plane_table, np) = hk.array(shape + 0x58)?;
    ensure!(count == 2 && hk.u32(shape + 0x4c)? == 8 && np == 6, "London original convex layout");
    let mut vertices = [Vec3::ZERO; 8];
    for (i, v) in vertices.iter_mut().enumerate() {
        let o = blocks + 48 * (i / 4) + 4 * (i % 4);
        *v = Vec3::new(hk.f32(o)?, hk.f32(o + 16)?, hk.f32(o + 32)?);
    }
    let mut planes = [(Vec3::ZERO, 0.); 6];
    for (i, (n, d)) in planes.iter_mut().enumerate() {
        let at = plane_table + 16 * i;
        (*n, *d) = (hk.vec3(at)?, hk.f32(at + 12)?);
    }
    let radius = hk.f32(shape + 0x10)?;
    let pat = hk.u32(shape + 8)?;
    ensure!((0. ..=0.1).contains(&radius) && pat & (PAT_PASS_THRU | PAT_WATER) == 0
        && vertices.iter().all(|v|v.is_finite())
        && planes.iter().all(|(n,d)|n.is_normalized() && d.is_finite()), "London blocker hull data");
    let triangles = hull(&vertices, &planes, radius).into_iter().map(|vertices| Triangle {
        vertices: vertices.map(|v|frame.transform_point3(v)), pat,
    }).collect::<Vec<_>>();
    ensure!(triangles.len() == 12, "London blocker hull winding");
    if bridge {
        ensure!(radius.to_bits() == 0.02f32.to_bits() && pat == 0, "Docks bridge rounded profile");
    }
    if winch {
        ensure!(radius.to_bits() == 0.02f32.to_bits() && pat == 0x1001_2301,
            "Docks original temporary blocker shape and surface");
    }
    convex(0, ConvexLeaf { points: &vertices, m:frame, radius, pat, faces:0..triangles.len() });
    // Already transformed from the installed starting joint frame. The
    // owner remains keyframed at its spawner, never a dynamic legacy body.
    let mut object = Object { triangles, ..Default::default() };
    if bridge {
        let features = feature_db(p, p.ptr(wrapper + 0x10)?)?.transformed(frame);
        ensure!(features.edges.len() == 4 && features.corners.len() == 8,
            "Docks bridge-48 has its original rails and corner features");
        object.features = features;
        object.joint = Some(joint);
        object.motion_type = Some(4);
    } else if winch {
        object.joint = Some(joint);
        object.motion_type = Some(4);
    }
    Ok(vec![object])
}

/// Level collision triangles (`COLLISION_DATA_HAVOK_BG`) and the level's
/// feature database (`FEATURE_DB_2`), in level space.
pub fn level_object(p: &Loaded) -> Result<Object> {
    level_object_visit(p, &mut |_| {})
}

/// The 3B6EE0 v3 background shape's selected material in the A05534
/// table. Kept separate from the generic PAT of a render/prop triangle.
/// Zero is no native source; a legitimate zero tag still has provenance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BackgroundSupportWord(u32);

impl BackgroundSupportWord {
    fn authored(layer: u8, low_word: u32) -> Self {
        let material_snow = (low_word & 0x20000) != 0;
        Self(0x8000_0000 | u32::from(layer) << 16 |
            u32::from(material_snow) << 18 | u32::from(low_word as u16))
    }

    pub(crate) fn ordinary_static_tag(self) -> Option<u16> {
        // 3B58B0 can change even a group-1 body's leaf to group 13 or
        // 14. Neither group is in the bound Rescuer slot-0 query 0x1A.
        let material = self.0 as u16;
        ((self.0 >> 16 == 0x8000)
            && material & (1 << 10) == 0).then_some(material)
    }

    pub(crate) fn excluded_snow_for_ordinary_support(self) -> bool {
        // 3B7040–3B705C, 3B739C: raw BG layer 2 publishes collidable
        // group 14 regardless of the exact material on a leaf. Original
        // Raycast 2420 -> 8CB0 rejects it for 0x8000001A before casting.
        self.0 & 0x8003_0000 == 0x8002_0000
    }
}

pub(crate) fn level_object_with_support(p: &Loaded) -> Result<(Object, Vec<BackgroundSupportWord>)> {
    let mut source = Vec::new();
    let object = level_object_visit(p, &mut |word| source.push(word))?;
    Ok((object, source))
}

fn level_object_visit(p: &Loaded, source: &mut impl FnMut(BackgroundSupportWord)) -> Result<Object> {
    let mut triangles = Vec::new();
    for item in p.directory.items.iter().filter(|i| i.kind == "COLLISION_DATA_HAVOK_BG") {
        let at = item.payload_offset as usize;
        let version = p.u32(at)?;
        if version <= 1 { continue; }
        if version >= 5 {
            uc3_background(p, at, &mut triangles, source)?;
            continue;
        }
        let raw_layer = p.data.get(at + 33).copied();
        let (records, subparts, n) = (p.ptr(at + 4)?, p.ptr(at + 8)?, p.u32(at + 0xc)? as usize);
        ensure!(n <= 4096, "ND level collision subparts");
        for i in 0..n {
            let sub = p.ptr(subparts + 4 * i)?;
            let record = records + 12 * i;
            let count = p.u32(record + 8)? as usize;
            let pats = if count == 0 { Vec::new() } else { (0..count).map(|k| p.u32(p.ptr(record + 4)? + 8 * k + 4)).collect::<Result<Vec<_>>>()? };
            let index_of = p.ptr(record).ok();
            let triangles_n = p.u32(sub + 0x10)? as usize;
            let (vertices, vstride) = (p.ptr(sub + 0x14)?, p.u32(sub + 0x18)? as usize);
            let (indices, istride) = (p.ptr(sub + 0x30)?, p.u32(sub + 0x34)? as usize);
            let int16 = *p.data.get(sub + 0x38).context("ND level subpart")? == 1;
            ensure!(triangles.len() + triangles_n <= MAX_TRIANGLES, "ND level collision triangle count");
            let vertex = |k: usize| -> Result<Vec3> { Ok(Vec3::new(p.f32(vertices + vstride * k)?, p.f32(vertices + vstride * k + 4)?, p.f32(vertices + vstride * k + 8)?)) };
            for t in 0..triangles_n {
                let at = indices + istride * t;
                let index = |k: usize| -> Result<usize> { if int16 { p.u16(at + 2 * k).map(usize::from) } else { p.u32(at + 4 * k).map(|v| v as usize) } };
                let (a, b, c) = (index(0)?, index(1)?, index(2)?);
                let k = match index_of {
                    Some(m) => usize::from(*p.data.get(m + t).context("ND level material index")?),
                    None => 0,
                };
                triangles.push(Triangle { vertices: [vertex(a)?, vertex(b)?, vertex(c)?], pat: pats.get(k).copied().unwrap_or(0) });
                // A05534 requires the table's index base and only reads
                // the byte index when the descriptor has >1 material.
                // Keep the old triangle/PAT decoder above independent.
                let word = if version == 3 && index_of.is_some() {
                    let material = (if count == 1 { pats.first() } else { pats.get(k) }).copied();
                    raw_layer.filter(|layer| *layer <= 2).zip(material)
                        .map_or_else(BackgroundSupportWord::default, |(layer, material)|
                            BackgroundSupportWord::authored(layer, material))
                } else { BackgroundSupportWord::default() };
                source(word);
            }
        }
    }
    let mut features = FeatureDb::default();
    for item in p.directory.items.iter().filter(|i| i.kind == "FEATURE_DB_2") {
        let db = feature_db(p, item.payload_offset as usize)?;
        append_edges(&mut features.edges, &db.edges);
        features.corners.extend(db.corners);
        features.query.extend(db.query);
    }
    Ok(Object { attachments:vec![],render_joint:None,mass_frame:None, motion_type:None, joint: None, triangles, features })
}

/// BCAS25009 Docks barges: 8CE74C reads the wrapper's external +24
/// shape; 8CE78C–8CE7AC constructs it through 8CE4E8 and installs it
/// on the embedded keyframed body. This is not background registration.
pub(crate) fn uc3_docks_external_geometry(
    p: &Loaded, expected: usize, bind: &dyn Fn(usize) -> Option<Mat4>,
) -> Result<Vec<Object>> {
    uc3_docks_shape_geometry(p, expected, &|i| i + 1, bind)
}

/// The animated stock ramp uses three nonconsecutive model joints. No
/// render geometry or replacement Havok body is substituted.
pub(crate) fn uc3_docks_ramp_geometry(
    p: &Loaded, bind: &dyn Fn(usize) -> Option<Mat4>,
) -> Result<Vec<Object>> {
    let joints = [0, 1, 5];
    let pieces = uc3_docks_shape_geometry(p, joints.len(), &|i| joints[i], bind)?;
    ensure!(pieces.iter().map(|p| p.triangles.len()).eq([58, 44, 24]),
        "Docks ramp exact external shape sizes");
    Ok(pieces)
}

fn uc3_docks_shape_geometry(
    p: &Loaded, expected: usize, joint_at: &dyn Fn(usize) -> usize,
    bind: &dyn Fn(usize) -> Option<Mat4>,
) -> Result<Vec<Object>> {
    let unique = |kind: &str| -> Result<usize> {
        let mut items = p.directory.items.iter().filter(|i| i.kind == kind);
        let at = items.next().with_context(|| format!("Docks {kind}"))?.payload_offset as usize;
        ensure!(items.next().is_none(), "ambiguous Docks {kind}");
        Ok(at)
    };
    let art = unique("ARTGROUP_DATA")?;
    let at = unique("COLLISION_DATA_FOREGROUND")?;
    ensure!(p.ptr(art + 0x28)? + 32 == unique("FOREGROUND_SECTION_2")?
        && p.ptr(art + 0x30)? + 32 == at
        && p.u32(at)? == 0x1004 && p.u32(at + 4)? as usize == expected,
        "Docks external body owner");
    let entries = p.ptr(at + 8)?;
    let mut out = Vec::with_capacity(expected);
    for i in 0..expected {
        let entry = p.ptr(entries + 4 * i)?;
        for (n, word) in [0, 0, 0, 0x3f80_0000, 0, 0, 0, 0x3f80_0000].into_iter().enumerate() {
            ensure!(p.u32(entry + 4 * n)? == word, "Docks descriptor local frame");
        }
        let joint = p.u32(entry + 0x20)? as usize;
        ensure!(joint == joint_at(i), "Docks external body joint order");
        let frame = bind(joint).filter(|m| m.is_finite()).context("Docks external body bind joint")?;
        let wrapper = p.ptr(entry + 0x28)?;
        ensure!(p.u32(wrapper + 4)? == 3, "Docks external body wrapper");
        let base = wrapper + 0x30;
        ensure!(p.data.get(base + 40..base + 54) == Some(b"hk_2010.2.0-r1"),
            "Docks external body Havok version");
        let hk = Packfile::read(&p.data, base)?;
        let r = hk.root;
        ensure!(hk.classes.get(&r).is_some_and(|name| name == "hkpRigidBody")
            && hk.b.get(r + 0xe8) == Some(&4) && hk.ptr(r + 0x10).is_err(),
            "Docks external shape must belong to a real keyframed body");
        for (n, axis) in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO].into_iter().enumerate() {
            ensure!(hk.vec3(r + 0xf0 + n * 0x10)? == axis, "Docks embedded body frame");
        }
        let mut triangles = Vec::new();
        uc3_quantized_shape(p, p.ptr(wrapper + 0x24)?, &mut triangles, &mut |_| {})?;
        ensure!(!triangles.is_empty(), "Docks external body has no triangles");
        for tri in &mut triangles {
            tri.vertices = tri.vertices.map(|v| frame.transform_point3(v));
            ensure!(tri.vertices.iter().all(|v| v.is_finite()), "Docks non-finite triangle");
        }
        let features = feature_db(p, p.ptr(wrapper + 0x10)?)?.transformed(frame);
        out.push(Object { joint: Some(joint), motion_type: Some(4), triangles, features,
            ..Default::default() });
    }
    Ok(out)
}

/// UC3 background collision (COLLISION_DATA_HAVOK_BG version 6, EBOOT
/// `sub_8CF088` → `sub_8CED88` → shape `sub_8CE4E8`, queries `sub_B3D890`).
///
/// Item +0x40 points at a shape record: AABB (6 floats), +0x18 leaf count,
/// +0x1c the same rounded up to four (box arrays), +0x20 section count, +0x24 surface count, then
/// sections `{first leaf, count}` (+0x28), section AABBs (+0x2c), leaf
/// AABBs (+0x30 and +0x38, 24 bytes `{min, max}`), leaf records (+0x34,
/// 16 bytes `{data, ?, u16 index count, u16 vertex count}`) and surfaces
/// (+0x3c, 12 bytes `{0, 0x3f80, PAT}`). A leaf's data holds 6-bit vertex
/// indices, 21 per 16-byte block, MSB first (`sub_B3AAB8`), padded to 16
/// bytes; then `u16 x, y, z` per vertex, interpolated across the +0x38 leaf
/// box by `q / 65535` (`sub_B3A588`), padded to 16 bytes; then a `u16` per
/// triangle (`sub_B3BB94` key).
fn uc3_background(p: &Loaded, at: usize, triangles: &mut Vec<Triangle>, source: &mut impl FnMut(BackgroundSupportWord)) -> Result<()> {
    let Ok(shape) = p.ptr(at + 0x40) else { return Ok(()) };
    uc3_quantized_shape(p, shape, triangles, source)
}

fn uc3_quantized_shape(p: &Loaded, shape: usize, triangles: &mut Vec<Triangle>,
    source: &mut impl FnMut(BackgroundSupportWord)) -> Result<()> {
    let (leaves, surfaces_n) = (p.u32(shape + 0x18)? as usize, p.u32(shape + 0x24)? as usize);
    ensure!(leaves <= 1 << 16 && surfaces_n <= 4096, "UC3 collision counts");
    let (records, boxes) = (p.ptr(shape + 0x34)?, p.ptr(shape + 0x38)?);
    let surfaces = p.ptr(shape + 0x3c).ok();
    let f = |a: usize| p.f32(a);
    for leaf in 0..leaves {
        let r = records + 16 * leaf;
        let data = p.ptr(r)?;
        let (indices_n, vertices_n) = (usize::from(p.u16(r + 8)?), usize::from(p.u16(r + 10)?));
        ensure!(indices_n % 3 == 0 && vertices_n <= 64, "UC3 collision leaf counts");
        let tris = indices_n / 3;
        let b = boxes + 24 * leaf;
        let (min, max) = (Vec3::new(f(b)?, f(b + 4)?, f(b + 8)?), Vec3::new(f(b + 12)?, f(b + 16)?, f(b + 20)?));
        let index_bytes = (((818_089_009u64 * (indices_n as u64 + 20)) >> 32) * 4) as usize & 0x1fff0;
        let vertex_bytes = (6 * vertices_n + 15) & !15;
        let block = p.data.get(data..data + index_bytes.max(16 * indices_n.div_ceil(21))).context("UC3 collision index block")?;
        let index = |k: usize| -> usize {
            let (blk, bit) = (k / 21, (k % 21) * 6);
            let word = u128::from_be_bytes(block[16 * blk..16 * blk + 16].try_into().expect("16-byte block"));
            ((word >> (122 - bit)) & 63) as usize
        };
        let vertex = |k: usize| -> Result<Vec3> {
            ensure!(k < vertices_n, "UC3 collision index beyond the leaf");
            let v = data + index_bytes + 6 * k;
            let q = Vec3::new(f32::from(p.u16(v)?), f32::from(p.u16(v + 2)?), f32::from(p.u16(v + 4)?)) / 65535.;
            Ok(min + (max - min) * q)
        };
        let keys = data + index_bytes + vertex_bytes;
        for t in 0..tris {
            let key = p.u16(keys + 2 * t)?;
            let pat = surfaces.and_then(|s| {
                let i = usize::from(key & 0x3f);
                (i < surfaces_n).then(|| p.u32(s + 12 * i + 8).ok()).flatten()
            }).unwrap_or(0);
            triangles.push(Triangle { vertices: [vertex(index(3 * t))?, vertex(index(3 * t + 1))?, vertex(index(3 * t + 2))?], pat });
            source(BackgroundSupportWord::default());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_support_filters_only_proven_coincident_snow() {
        let base = Triangle {
            vertices: [[-1., 0., -1.], [1., 0., 1.], [1., 0., -1.]].map(Vec3::from_array),
            pat: 29,
        };
        let floor = BackgroundSupportWord::authored(0, 29);
        let snow = BackgroundSupportWord::authored(2, 0x20000);
        let unknown = BackgroundSupportWord::default();
        let snow_leaf = BackgroundSupportWord::authored(0, 0x20000);
        let no_stand_leaf = BackgroundSupportWord::authored(0, 0x400);
        let mut overlay = Triangle { pat: 0x20000, ..base };
        let cast = |triangles: &[Triangle], source: &[BackgroundSupportWord]| {
            let mut world = crate::ground::Ground::default();
            world.add_observed_collision(triangles, source);
            world.prepare();
            let root = Vec3::new(0.3, 0.2, 0.);
            let sample = world.npc_support_ray(root, Vec3::Y);
            assert_eq!(sample.hit, world.character_ray_owned(sample.from.to_array(), sample.to.to_array()));
            assert!(sample.hit.is_some());
            sample.native_ordinary_tag
        };
        assert_eq!(cast(&[base, overlay], &[floor, snow]), Some(29));
        assert_eq!(cast(&[overlay, base], &[snow, floor]), Some(29));
        assert_eq!(cast(&[base, overlay], &[floor, unknown]), None);
        assert_eq!(cast(&[base, overlay], &[floor, floor]), None);
        assert_eq!(cast(std::slice::from_ref(&overlay), &[snow]), None);
        assert_eq!(cast(std::slice::from_ref(&overlay), &[snow_leaf]), None);
        assert_eq!(cast(std::slice::from_ref(&overlay), &[no_stand_leaf]), None);
        for v in &mut overlay.vertices { v.y += 0.001; }
        assert_eq!(cast(&[overlay, base], &[snow, floor]), None,
            "do not retrofit a different floor or change the legacy ray geometry");
    }

    #[test]
    fn shimmy_room_uses_the_requested_chain_and_original_comparison() {
        // tools/replay_nd_shimmy_reach.py: same owner, unobstructed
        // short current edge and a separate linked continuation.
        let edge = |len, prev, next| Edge {
            p0: Vec3::ZERO, p1: Vec3::X * len, n0: Vec3::Y, n1: Vec3::Z,
            prev, next, flags: EDGE_CAN_HANG,
        };
        let mut db = [edge(0.085, None, Some(1)), edge(0.115, Some(0), None)];
        let room = |db: &[Edge]| has_shimmy_room(db, 0, 0.0425, Vec3::X);
        assert!(room(&db)); // .0425 + .115 - .05
        assert!(!has_shimmy_room(&db, 0, 0.0425, -Vec3::X));
        assert!(!has_shimmy_room(&db, 0, 0.085, Vec3::X));
        db[1].flags = 0;
        assert!(!room(&db));
        db[1].flags = EDGE_LADDER;
        assert!(room(&db));
        db[1].n1 = Vec3::X;
        assert!(!room(&db));
        let short = [edge(0.061519, None, Some(1)), edge(0.028492, Some(0), None)];
        assert!(!has_shimmy_room(&short, 1, 0.014246, -Vec3::X));
        assert!(!has_shimmy_room(&short, 1, 0.014246, Vec3::X));
        let straight = [edge(0.5, None, None)];
        assert!(!has_shimmy_room(&straight, 0, f32::from_bits(0x3dd7_0a3d), -Vec3::X));
        assert!(has_shimmy_room(&straight, 0, f32::from_bits(0x3dd7_0a3e), -Vec3::X));
    }

    #[test]
    fn static_pullup_cannot_use_a_distant_seam_even_next_to_a_free_end() {
        let e = |prev, next, flags| Edge { p0: Vec3::ZERO, p1: Vec3::X * 2.,
            n0: Vec3::Y, n1: Vec3::Z, prev, next, flags };
        let mut db = [e(None, Some(1), EDGE_CAN_HANG), e(Some(0), None, EDGE_CAN_STAND)];
        assert!(chain_has_standing_edge(&db, 0));
        assert!(!level_pullup_has_linked_stand(&db, 0, 0.1));
        assert!(!level_pullup_has_linked_stand(&db, 0, 1.54));
        assert!(level_pullup_has_linked_stand(&db, 0, 1.56));
        db[0] = e(Some(1), None, EDGE_CAN_HANG);
        assert!(!level_pullup_has_linked_stand(&db, 0, 1.9));
        assert!(!level_pullup_has_linked_stand(&db, 0, 0.46));
        assert!(level_pullup_has_linked_stand(&db, 0, 0.44));
        assert!(!level_pullup_has_linked_stand(&db, 2, 0.));
    }

    #[test]
    fn standing_requires_a_link_from_the_original_grip_even_on_coincident_geometry() {
        let e = |prev, next, flags| Edge { p0: Vec3::ZERO, p1: Vec3::X,
            n0: Vec3::Y, n1: Vec3::Z, prev, next, flags };
        for n in [4, 66] {
            let mut db = vec![e(None, None, 0xa005); n];
            db[0].next = Some(1); db[1].next = Some(0); // Closed non-standing rail.
            db[2].flags |= EDGE_CAN_STAND; // Coincident, but unrelated.
            assert!(!chain_has_standing_edge(&db, 0));
            db[1].prev = Some(2);
            assert!(chain_has_standing_edge(&db, 0)); // Linked, including second hop.
            db[1].prev = Some(n + 1);
            assert!(!chain_has_standing_edge(&db, 0));
        }
    }

    #[test]
    fn hull_of_a_cube_has_twelve_outward_triangles() {
        let r = 0.1;
        // Vertices shrunk by the radius; planes at the unit cube's faces.
        let s = 0.5 - r;
        let vertices: Vec<Vec3> = (0..8).map(|i| Vec3::new(if i & 1 == 0 { -s } else { s }, if i & 2 == 0 { -s } else { s }, if i & 4 == 0 { -s } else { s })).collect();
        let planes = [(Vec3::X, -0.5), (-Vec3::X, -0.5), (Vec3::Y, -0.5), (-Vec3::Y, -0.5), (Vec3::Z, -0.5), (-Vec3::Z, -0.5)];
        let tris = hull(&vertices, &planes, r);
        assert_eq!(tris.len(), 12);
        for t in &tris {
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let c = (t[0] + t[1] + t[2]) / 3.;
            assert!(n.dot(c) > 0., "outward winding");
            assert!(t.iter().all(|v| v.abs().max_element() > 0.499), "faces on the planes");
        }
    }
}


/// Separate actor accessory pack (not the owner's main body). The embedded
/// skeleton's body order is not interchangeable with the render palette.
pub(crate) fn jointed_accessory(p:&Loaded,s:&crate::skeleton::Skeleton)->Result<crate::gadget::Definition>{
    let item=p.directory.items.iter().find(|i|i.kind=="COLLISION_HAVOK_JOINTED").context("jointed accessory item")?;
    let at=item.payload_offset as usize;let size=p.u32(at+16)? as usize;
    let end=(at+32).checked_add(size).context("accessory size")?;
    let b=p.data.get(..end).context("truncated accessory")?;
    Packfile::read(b,at+32)?.gadget(s)
}
/// Main actor, not the extra physics slot used by hair. Resolve both the
/// embedded skeleton and the from-ragdoll mapping: rigid body order is NOT
/// the render hierarchy, and intermediary chain joints have no simple map.
pub(crate) fn actor_physics(
    p: &Loaded,
    s: &crate::skeleton::Skeleton,
) -> Result<crate::character_physics::Rig> {
    for item in &p.directory.items {
        let at = item.payload_offset as usize;
        let base = match item.kind.as_str() {
            "JOINT_HIERARCHY" => {
                let Ok(aux) = p.ptr(at + 0x18) else { continue };
                let Ok(wrapper) = p.ptr(aux + 0x4c) else {
                    continue;
                };
                wrapper + 16
            }
            "COLLISION_HAVOK_JOINTED" => at + 32,
            _ => continue,
        };
        if p.data.get(base..base + 8) == Some(&[0x57, 0xe0, 0xe0, 0x57, 0x10, 0xc0, 0xc0, 0x10]) {
            return Packfile::read(&p.data, base)?.character(s);
        }
    }
    anyhow::bail!("actor has no attached physics skeleton")
}

impl Packfile<'_> {
    fn character(&self, s: &crate::skeleton::Skeleton) -> Result<crate::character_physics::Rig> {
        use crate::character_physics::{Capsule, Limit, Link, Rig};
        let class = |o: usize, n: &str| self.classes.get(&o).is_some_and(|v| v == n);
        let (&rag, _) = self
            .classes
            .iter()
            .find(|(_, v)| v.as_str() == "hkaRagdollInstance")
            .context("actor ragdoll")?;
        let (list, n) = self.array(rag + 8)?;
        let (ix, nj) = self.array(rag + 32)?;
        ensure!(
            n > 1 && n <= 128 && nj >= n && nj <= 1024,
            "actor body/bone count"
        );
        let es = self.ptr(rag + 44)?;
        let (&mapper, _) = self
            .classes
            .iter()
            .find(|(o, c)| {
                c.as_str() == "hkaSkeletonMapperData" && self.pointers.get(o) == Some(&es)
            })
            .context("actor from-ragdoll mapper")?;
        let (maps, nm) = self.array(mapper + 8)?;
        let (chains, nc) = self.array(mapper + 20)?;
        ensure!(nm <= nj && nc <= nj, "actor mapper bounds");
        let body_ptrs = (0..n)
            .map(|i| self.ptr(list + 4 * i))
            .collect::<Result<Vec<_>>>()?;
        let index = |j: usize| -> Result<usize> {
            ensure!(j < nj, "actor physics bone");
            let i = self.u32(ix + 4 * j)? as usize;
            ensure!(i < n, "invalid body ID");
            Ok(i)
        };
        let frame = |o: usize| -> Result<Mat4> {
            let m = Mat4::from_cols(
                self.vec3(o)?.extend(0.),
                self.vec3(o + 16)?.extend(0.),
                self.vec3(o + 32)?.extend(0.),
                self.vec3(o + 48)?.extend(1.),
            );
            ensure!(
                m.is_finite() && (m.determinant() - 1.).abs() < 0.01,
                "invalid HK joint frame"
            );
            Ok(m)
        };
        let mut map = vec![None; n];
        for k in 0..nm {
            let e = maps + 64 * k;
            let ids = self.u32(e)?;
            let i = index((ids >> 16) as usize)?;
            let j = (ids & 65535) as usize;
            ensure!(
                j < s.names.len() && map[i].is_none(),
                "invalid mapped joint"
            );
            let rotation = glam::Quat::from_xyzw(
                self.f32(e + 32)?,
                self.f32(e + 36)?,
                self.f32(e + 40)?,
                self.f32(e + 44)?,
            );
            let t = self.vec3(e + 16)?;
            ensure!(
                t.is_finite()
                    && rotation.is_normalized()
                    && self.vec3(e + 48)?.abs_diff_eq(Vec3::ONE, 1e-4),
                "invalid actor mapper transform"
            );
            map[i] = Some((j, Mat4::from_rotation_translation(rotation, t)));
        }
        let (parents, np) = self.array(es + 4)?;
        ensure!(np == nj, "actor hierarchy size");
        let mut spans = vec![];
        for k in 0..nc {
            let e = chains + 112 * k;
            let src = self.u32(e)?;
            let dst = self.u32(e + 4)?;
            let (from, to) = ((src >> 16) as usize, (src & 65535) as usize);
            let (a, b) = (index(from)?, index(to)?);
            ensure!(
                map[a].is_some_and(|m| m.0 == (dst >> 16) as usize)
                    && map[b].is_some_and(|m| m.0 == (dst & 65535) as usize),
                "unknown actor mapper chain"
            );
            let mut p = to;
            for _ in 0..nj {
                let at = parents + 2 * p;
                p = u16::from_be_bytes(self.b.get(at..at + 2).context("actor parent")?.try_into()?)
                    as usize;
                if p == from {
                    break;
                }
                spans.push((index(p)?, a, b));
            }
            ensure!(p == from, "cyclic physics chain");
        }
        let mut bodies = Vec::with_capacity(n);
        for (i, &r) in body_ptrs.iter().enumerate() {
            let shape = self.ptr(r + 16)?;
            ensure!(
                class(r, "hkpRigidBody") && class(shape, "hkpCapsuleShape"),
                "unsupported actor shape"
            );
            let inverse_mass = self.f32(r + 428)?;
            let inverse_inertia = self.vec3(r + 416)?;
            let radius = self.f32(shape + 16)?;
            ensure!(
                inverse_mass.is_finite()
                    && inverse_mass > 0.
                    && radius > 0.
                    && radius.is_finite()
                    && inverse_inertia.is_finite()
                    && inverse_inertia.min_element() > 0.,
                "invalid actor mass/shape"
            );
            ensure!(
                map[i].is_some() || spans.iter().any(|s| s.0 == i),
                "unmapped actor body"
            );
            // BCAS20097 class metadata: hkpEntity.material +84 (D89F00),
            // friction +4, restitution +8 (E1A8E0/E1A8F8). hkMotionState
            // damping at A4/A8 (D8DFB0/D8DFC8).
            bodies.push(Capsule {
                map: map[i],
                bind: frame(r + 0xf0)?,
                mass: inverse_mass.recip(),
                inertia: inverse_inertia.recip(),
                center: self.vec3(r + 368)?,
                ends: [self.vec3(shape + 32)?, self.vec3(shape + 48)?],
                radius,
                friction: self.f32(r + 0x88)?,
                restitution: self.f32(r + 0x8c)?,
                damping: [self.f32(r + 0x194)?, self.f32(r + 0x198)?],
            });
        }
        let (constraints, nn) = self.array(rag + 20)?;
        ensure!(nn + 1 == n, "unrecognized actor graph");
        let mut links = Vec::with_capacity(nn);
        for k in 0..nn {
            let c = self.ptr(constraints + 4 * k)?;
            let d = self.ptr(c + 12)?;
            let part = |ptr: usize| {
                body_ptrs
                    .iter()
                    .position(|&b| b == ptr)
                    .context("actor link target")
            };
            let child = part(self.ptr(c + 20)?)?;
            let parent = part(self.ptr(c + 24)?)?;
            ensure!(
                child != parent && self.u32(d + 16)? >> 16 == 2 && self.b.get(d + 0xa2) == Some(&0),
                "unsupported actor frame or enabled angular motor"
            );
            let limit = if class(d, "hkpLimitedHingeConstraintData") {
                ensure!(self.u32(d + 0xc0)? == 0x000e0100, "unsupported hinge axis");
                Limit::Hinge([self.f32(d + 0xc4)?, self.f32(d + 0xc8)?])
            } else if class(d, "hkpRagdollConstraintData") {
                ensure!(
                    self.u32(d + 0x110)? == 0x00100100
                        && self.u32(d + 0x114)? >> 16 == 0
                        && self.u32(d + 0x124)? == 0x00100100
                        && self.u32(d + 0x128)? >> 16 == 0x0101,
                    "unsupported actor cone axis"
                );
                Limit::Cone {
                    twist: [self.f32(d + 0x104)?, self.f32(d + 0x108)?],
                    swing: self.f32(d + 0x11c)?,
                    plane: [self.f32(d + 0x12c)?, self.f32(d + 0x130)?],
                }
            } else {
                anyhow::bail!("unresolved actor constraint")
            };
            links.push(Link {
                child,
                parent,
                frames: [frame(d + 32)?, frame(d + 96)?],
                limit,
            });
        }
        ensure!(bodies[0].map.is_some(), "missing root");
        Ok(Rig {
            bodies,
            links,
            spans,
            parents: s.parents.clone(),
            names: s.names.clone(),
        })
    }
}
