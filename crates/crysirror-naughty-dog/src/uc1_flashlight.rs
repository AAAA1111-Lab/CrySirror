// SPDX-License-Identifier: MPL-2.0
//! Original Temple flashlight producer and drawable. The native flashlight
//! is a leased actor/gadget with a light-source joint, not a camera light.
use anyhow::{Context, Result, ensure};
use glam::Mat4;
use crate::{dc::{Dc,sid}, mesh::Loaded, uc1_region::{RetailRegion,lambda}};

pub(crate) const CONTACT:&str="activate-flashlight-1";
pub(crate) const RESOURCE:&str="flashlight";
pub(crate) const SOCKET:&str="light_source";

const WORDS:&[u32]=&[
    0x0c000000,0x09000000,0x15000000,0x0c010100,0x09010100,0x0c020200,0x09020200,
    0x16400100,0x16410200,0x1b000002,0x2e150000,
    0x0c000000,0x09000000,0x15000000,0x0c010300,0x09010100,0x0c020400,0x09020200,
    0x16400100,0x16410200,0x1b000002,0x2f1f0000,
    0x0c000500,0x09000000,0x15000000,0x1c000000,
    0x0c000600,0x09000000,0x15000000,0x1c000000,0x2d1f0000,
    0x0c000700,0x09000000,0x15000000,0x0c010800,0x09010100,0x16400100,0x1c000001,0,
];
const ARGS:[u32;9]=[
    sid("task-active?"),sid("temple-1"),sid("forward-trip"),sid("temple-0"),sid("temple-found"),
    sid("give-player-flashlight"),sid("give-sullivan-flashlight"),sid("igc-activate"),sid("temple-cower-from-bats"),
];

/// The equipment gate (two alternate active tasks) is separate from the
/// bat cue. Recognize the full stock bytecode rather than attaching a
/// light on every Temple-region entry or synthesizing a game progress flag.
pub(crate) fn contact(dc:&mut Dc,pak:&Loaded,row:&RetailRegion)->Result<Option<u32>>{
    use crate::trigger::Shape;
    let r=&row.region;
    let [Some(enter),None,None]=row.callbacks else {return Ok(None)};
    if r.name!=CONTACT || r.id!=sid(CONTACT) || r.flags!=0 || !r.categories.is_empty()
        || !r.properties.is_empty() || !matches!(enter,0x17400|0x17f50)
        || !matches!(r.shapes.as_slice(),[Shape::Uc1Planes(faces)] if faces.len()==6) {
        return Ok(None);
    }
    let root=lambda(dc,pak,enter)?;
    let (args,words)=crate::script::lambda_code(dc,root)?;
    if words!=WORDS {return Ok(None)}
    for (i,id) in ARGS.into_iter().enumerate() {
        if dc.mem.u32(args+4*i as u32)?!=id{return Ok(None);}
    }
    Ok(Some(root))
}

/// Stock gadget source frame at the end of the actual rest joint
/// hierarchy. This describes the asset only, not the camera-dependent
/// final cone/mask transform computed by the PS3 renderer.
pub(crate) fn source(rest:&crate::skeleton::Skeleton)->Option<Mat4>{
    let mut next=Some(rest.names.iter().position(|name|name==SOCKET)?);
    let mut frame=Mat4::IDENTITY;
    for _ in 0..rest.parents.len(){
        let index=next?;
        let (t,q,s)=*rest.rest.get(index)?;
        frame=Mat4::from_scale_rotation_translation(s,q,t)*frame;
        next=*rest.parents.get(index)?;
        if next.is_none(){return frame.is_finite().then_some(frame)}
    }
    None
}

pub(crate) struct Drawable {
    pub(crate) meshes:Vec<crate::mesh::Mesh>,
    pub(crate) skeleton:crate::skeleton::Skeleton,
    pub(crate) idle:crate::anim::Clip,
    pub(crate) source:Mat4,
}

/// Resolve the exact resource and rig before admitting a render owner.
/// No missing socket substitutes the camera or the actor origin.
pub(crate) fn drawable(pak:&Loaded)->Result<Drawable>{
    ensure!(pak.directory.items.iter().any(|x|x.name==RESOURCE && x.kind=="ARTGROUP_DATA"),
        "UC1 missing authored flashlight art");
    let skeleton=crate::skeleton::of_package(pak)?.context("UC1 flashlight native hierarchy")?;
    ensure!(skeleton.names==["root",SOCKET] && skeleton.parents==[None,Some(0)],
        "UC1 flashlight native hierarchy identities");
    let source=source(&skeleton).context("UC1 flashlight end-of-gadget joint")?;
    let (name,at)=crate::anim::items(pak).find(|(n,_)|*n=="idle").context("UC1 flashlight idle clip")?;
    ensure!(crate::anim::controller_clip_binds(pak,at,&skeleton)?,"UC1 flashlight idle animation bank");
    let idle=crate::anim::decode(pak,at,name,skeleton.animated)?;
    ensure!(idle.fps.is_finite() && idle.fps>0. && idle.unsupported.is_empty(),"UC1 flashlight idle pose");
    let mut meshes=crate::scene::meshes_of(pak,&pak.directory)?;
    ensure!(meshes.iter().any(|m|m.fragments.iter().any(|f|!f.triangles.is_empty())),"UC1 flashlight no drawable triangles");
    crate::scene::place_art_group(&mut meshes);
    Ok(Drawable { meshes,skeleton,idle,source })
}

/// The two native particle programs selected at PPU 0x26fa48. The
/// emissive halo is a separate visual from the projected light/mask;
/// do not approximate the lamp by enlarging the halo or vice versa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Halo {
    pub(crate) material:u32,
    pub(crate) size:[f32;3],
    pub(crate) color:[f32;4],
    pub(crate) birth_tick_bits:u32,
    pub(crate) scalar_5c:f32,
    pub(crate) scalar_7c:f32,
}

impl Halo {
    pub(crate) const MATERIAL:u32=0xa57e_adf1;

    pub(crate) fn from_stock(bank:&crate::uc1_particles::Bank,cs_packet:bool)->Result<Option<Self>>{
        use crate::uc1_particles::{DispatchFrame,LegacyDispatch};
        fn row(opcode:u16,dst:u16,a:u16,b:u16,c:u16)->LegacyDispatch{
            LegacyDispatch{opcode,arguments:[dst,a,b,c,0,0,0]}
        }
        let (group, emitter)=if cs_packet {("group-flashlight-beam-cs","part-flashlight-halo-cs")}
            else {("group-flashlight-beam","part-flashlight-halo")};
        let Some(g)=bank.groups.get(&sid(group)).filter(|g|g.name==group) else{return Ok(None)};
        let [e]=g.emitters.as_slice() else{return Ok(None)};
        if e.name!=emitter || e.variant!=0x8000 || e.materials!=[Self::MATERIAL]
            || g.constants.len()!=18 || g.constants[..12].iter().any(|&word|word!=0)
            || e.dispatch[0]!=[row(4,0x64,0x1b0,0,0),row(4,0x30,0x1b4,0,0),
                row(4,0x34,0x1b4,0,0),row(4,0x38,0x1b4,0,0),row(4,0x3c,0x1b8,0,0),
                row(0x14,0x20,0x1bc,0x1bc,0x1bc),row(4,0x5c,0x1c0,0,0),row(4,0x7c,0x1c4,0,0)]
            || e.dispatch[1]!=[row(0x19,0x10,0x10,0x40,0x180)] {return Ok(None)}
        let mut data=[0u32;32];
        let group=[0u32;32];
        DispatchFrame{particle:&mut data,group:&group,constants:&g.constants}.execute(&e.dispatch[0])?;
        let size=std::array::from_fn(|i|f32::from_bits(data[8+i]));
        let color=std::array::from_fn(|i|f32::from_bits(data[12+i]));
        let scalar_5c=f32::from_bits(data[0x5c/4]);
        let scalar_7c=f32::from_bits(data[0x7c/4]);
        ensure!(size.into_iter().chain(color).chain([scalar_5c,scalar_7c]).all(f32::is_finite),
            "UC1 flashlight halo native constants");
        Ok(Some(Self{material:Self::MATERIAL,size,color,birth_tick_bits:data[0x64/4],scalar_5c,scalar_7c}))
    }
}

/// Native 0x190700/0x1921d8 change Sullivan's *existing* gadget's locator
/// and parent-local pose; the wrappers do not spawn a second actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SullivanSocket { Hand, Waist }

impl SullivanSocket {
    /// Native character table at 0x797148/14c binds r_wrist to
    /// targRWrist; 0x797118/11c binds pelvis to targPelvis.
    pub(crate) const fn bone(self) -> &'static str {
        match self { Self::Hand => "r_wrist", Self::Waist => "pelvis" }
    }

    pub(crate) fn authored_rest(self, rig: &crate::skeleton::Skeleton) -> Option<Mat4> {
        let mut matches = rig.names.iter().enumerate().filter(|(_,name)|name.as_str()==self.bone());
        let (index,_) = matches.next()?;
        if matches.next().is_some() || (self==Self::Waist && index!=2) { return None; }
        let inverse = Mat4::from_cols_array(rig.inverse_bind.get(index)?);
        let matrix = inverse.inverse();
        matrix.is_finite().then_some(matrix)
    }

    pub(crate) fn native(self)->u32{
        match self {Self::Hand=>sid("targRWrist"),Self::Waist=>sid("targPelvis")}
    }

    /// Exact mounted PS3 local pose, in native xyz/xyzw order.
    pub(crate) fn local_bits(self)->[u32;7]{
        match self {
            Self::Hand=>[0xbd6d_9168,0x3d4c_cccd,0xbd8f_5c29,0x3f42_d8f5,0x3f21_a2f9,0xbddb_0bbf,0xbdd2_b453],
            Self::Waist=>[0x3df9_db23,0xbe19_999a,0x3e0f_5c29,0x3d60_2894,0x3f34_7fdc,0xbf34_304d,0xbd88_8de6],
        }
    }

    /// Resolve only from the caller's live native locator. This does not
    /// turn a rest skeleton or frozen camera into a live wrist sample.
    pub(crate) fn frame(self,joint:Mat4,source:Mat4)->Option<(Mat4,Mat4)>{
        attached_frames(self.local_bits(),joint,source)
    }
}

/// The two independently allocated 0x26fa68 gadgets both start in
/// targPelvis, but do not share the same native attachment transform.
/// Drake 0x2c59b8..2c5b8c and Sullivan 0x3cec7c..3cee30 supply these
/// seven words in their respective ProcessFlashlight creation packet.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Owner { Drake, Sullivan }

impl Owner {
    pub(crate) fn birth_bits(self) -> [u32; 7] {
        match self {
            Self::Drake => [0x3df9_db23,0xbdf5_c28f,0x3d8f_5c29,
                0x3d70_69db,0x3f3f_29c3,0xbf28_d552,0xbd81_7515],
            Self::Sullivan => SullivanSocket::Waist.local_bits(),
        }
    }
    pub(crate) const fn initial_target(self) -> u32 { sid("targPelvis") }
    /// The original character target table names both sides of these
    /// pairs, e.g. PS3 0x797118/0x79711c and UC1 rig joint index 2.
    pub(crate) const fn initial_bone(self) -> &'static str { "pelvis" }

    pub(crate) fn initial_frames(self, target: Mat4, stock_model_source: Mat4) -> Option<(Mat4, Mat4)> {
        attached_frames(self.birth_bits(), target, stock_model_source)
    }
}

fn attached_frames(bits: [u32; 7], target: Mat4, source: Mat4) -> Option<(Mat4, Mat4)> {
    use glam::{Quat,Vec3};
    if !target.is_finite() || !source.is_finite() { return None }
    let [x,y,z,qx,qy,qz,qw] = bits.map(f32::from_bits);
    let body = target * Mat4::from_rotation_translation(Quat::from_xyzw(qx,qy,qz,qw).normalize(),
        Vec3::new(x,y,z));
    let lens = body * source;
    (body.is_finite() && lens.is_finite()).then_some((body,lens))
}

/// Pass 399/401/403 writes the halo's visibility; 398/400 read
/// HaloBrightnessSampler and the original flare color. Pass 402
/// differs and must never inherit those inputs or the ordinary program.
pub(crate) struct HaloAssets {
    pub(crate) texture:crate::uc1_particles::ShaftTexture,
    pub(crate) material:crate::uc1_particles::Material,
}

impl HaloAssets {
    pub(crate) fn from_stock(pak:&Loaded,reader:&dyn crysirror_core::service::AssetReader)->Result<Self>{
        use crate::uc1_particles::{self as particles,Sampler};
        const FLARE:u32=0xdf95_7b60;
        let table=pak.directory.items.iter().find(|p|p.kind=="MATERIAL_TABLE_1")
            .context("UC1 particle material table for flashlight halo")?.payload_offset as usize;
        let m=particles::materials(pak,table,&[Halo::MATERIAL].into_iter().collect())?
            .remove(&Halo::MATERIAL).context("UC1 flashlight lens flare material")?;
        ensure!(m.name=="General/Particles/lensflare/Default" && m.passes.len()==6,
            "UC1 native flashlight material class");
        let simple=0x833e_321b_5c5e_ec58;
        let special=0xb4e7_911a_976d_8312;
        let visible=0x913f_3a63_9b74_f3f6;
        let mask=0x048e_d23a_5535_e05d;
        for (i,(program,mode,v,f,v_len,f_len,draw)) in [
            (398,0,simple,visible,13,528,true),
            (399,1,simple,mask,13,112,false),
            (400,2,simple,visible,13,528,true),
            (401,1,simple,mask,13,112,false),
            (402,3,special,0x4fb0_08e0_b87f_1a40,16,1472,true),
            (403,1,special,mask,16,112,false),
        ].into_iter().enumerate() {
            let p=&m.passes[i];
            ensure!((p.shader_index,p.draw_mode,p.vertex_hash,p.fragment_hash,p.vertex_instructions,p.fragment_bytes)==
                (program,mode,v,f,v_len,f_len),"UC1 flashlight native halo pass {program}");
            let sampler=if !draw {Vec::new()}
                else if program==402 {vec![(0,Sampler::Material(FLARE))]}
                else {vec![(0,Sampler::Renderer("HaloBrightnessSampler".to_owned())),(1,Sampler::Material(FLARE))]};
            let state=if draw {[0x7a000000,0x02070203,0x00010001,0x00010001]}
                else {[0xf9800000,0x02070203,0x00010001,0]};
            ensure!(p.state==state && p.samplers.iter().eq(sampler.iter().map(|(unit,source)|(unit,source))),
                "UC1 flashlight native halo pass resources/state {program}");
        }
        let texture=particles::native_particle_texture(pak,reader,FLARE,"rainbowflare-color.tga",[1024,1024],11)?;
        Ok(Self{texture,material:m})
    }
}
