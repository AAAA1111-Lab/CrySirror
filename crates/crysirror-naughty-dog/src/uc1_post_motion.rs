// SPDX-License-Identifier: MPL-2.0
//! Retail UC1 postprocess motion shaders. These pass IDs are local to
//! the original material, not the PPU technique registration IDs.
use crate::mesh::Loaded;
use anyhow::{Context,Result,ensure};
use std::{collections::BTreeMap,fmt::Write};

#[derive(Debug)]
pub(crate) struct MotionPass {
    pub selector:u32,
    pub name:&'static str,
    pub textures:u8,
    pub taps:[u16;6],
    pub shader:String,
    pub slots:Vec<String>,
    pub bytecode_bytes:usize,
    pub instructions:usize,
}

fn text(p:&Loaded,a:usize)->Result<&str>{
    let bytes=p.data.get(a..).context("UC1 post binding address")?;
    let end=bytes.iter().take(160).position(|v|*v==0).context("UC1 post binding string")?;
    Ok(std::str::from_utf8(&bytes[..end])?)
}

fn hash(bytes:&[u8])->u64{
    bytes.iter().fold(0xcbf2_9ce4_8422_2325,|h,v|(h^u64::from(*v)).wrapping_mul(0x100_0000_01b3))
}

pub(crate) fn read(p:&Loaded)->Result<Option<[MotionPass;9]>> {
    let Some(item)=p.directory.items.iter().find(|i|i.kind=="MATERIAL_TABLE_1")else{return Ok(None);};
    let table=item.payload_offset as usize;
    if p.u32(table+12)?!=1{return Ok(None);}
    let material=p.ptr(p.ptr(table+0x20)?)?;
    if text(p,p.ptr(material)?)?!="postprocess1"{return Ok(None);}
    ensure!(p.u32(material+12)?==128,"UC1 postprocess1 material pass count");
    Ok(Some([compile(p,table,material,0x60)?,compile(p,table,material,0x61)?,
        compile(p,table,material,0x62)?,compile(p,table,material,0x63)?,
        compile(p,table,material,0x64)?,compile(p,table,material,0x1a)?,
        compile(p,table,material,0x22)?,compile(p,table,material,0x07)?,
        compile(p,table,material,0x08)?]))
}
fn compile(p:&Loaded,table:usize,material:usize,selector:u32)->Result<MotionPass>{
    let shaders=p.ptr(table+0x1c)?;
    let pass=p.ptr(p.ptr(material+16)?+4*selector as usize)?;
    ensure!(p.u32(pass+4)?==selector,"UC1 motion shader selector mismatch");
    let data=p.ptr(p.ptr(pass+16)?)?;
    ensure!(p.u32(data)?==selector,"UC1 motion source shader index");
    let index=shaders+24*selector as usize;
    let vp=p.ptr(index+16)?;
    let fp=p.ptr(index+20)?;
    let vb=vp+p.u32(vp+16)? as usize;
    let fb=fp+p.u32(fp+16)? as usize;
    let (name,slots,bytes,count,signature,expected_taps,expected_fences,end)=match selector {
        0x07=>("sourcedepthbuffer",0,128,5,0xf85a_f6f8_1767_8a0b,[1,0,0,0,0,0],0,0x05000e81),
        0x08=>("sourceinvdepthbuffer",0,160,6,0x6b44_e0dc_59bc_8436,[1,0,0,0,0,0],0,0x03000e81),
        0x1a=>("srcdofblurtonemapbloomtintmotionblurcombo",7,592,25,0xc25b_d292_feaa_195a,
            [1,1,1,1,0,1],0,0x01401081),
        0x22=>("srcdofblurtonemapbloomtintmotionblurblendcombo",7,672,29,0x4e54_99a1_3b72_56af,
            [1,1,1,1,1,1],0,0x01401081),
        0x60=>("createmotionbluruvimage",10,832,32,0xe0c0_03e3_c612_44b5,[1,0,0,0,0,0],0,0x02400681),
        0x61=>("createmotionbluruvimageforchase",19,1536,60,0xbdfe_9d1e_4514_75c9,[1,0,0,0,0,0],0,0x04000681),
        0x62=>("blendmotionbluruvimage",0,304,14,0x5f81_f2c3_f5af_b574,[1,1,0,0,0,0],0,0x01400881),
        0x63=>("copymotionbluruvimage",0,288,13,0xfb12_ab8c_3214_c26d,[0,1,0,0,0,0],0,0x01400881),
        0x64=>("createmotionblurimage",2,2896,161,0x15a8_072c_5b91_a046,[16,15,0,0,0,0],6,0x01401081),
        _=>unreachable!("only the known stock motion passes"),
    };
    let state=p.ptr(p.ptr(table+0x24)?+4*selector as usize)?;
    ensure!(text(p,p.ptr(state)?)?=="postprocess" && text(p,p.ptr(state+4)?)?==name,
        "UC1 original motion technique name");
    let texture_count=expected_taps.iter().filter(|v|**v!=0).count();
    ensure!(p.u16(vp)?==5 && p.u32(vp+20)?==1 && p.u32(vp+24)?==467
        && hash(p.data.get(vb..vb+80).context("UC1 post VP bytes")?)==0xe050_dd78_b2f8_f721
        && (p.u32(fp)?,p.u32(fp+20)?)==(bytes as u32,slots as u32)
        && hash(p.data.get(fb..fb+bytes).context("UC1 post FP bytes")?)==signature,
        "UC1 motion producer stock program shape/signature");
    ensure!(p.u32(data+16)?==(slots+1+texture_count) as u32,"UC1 motion producer binding row count");
    let mut fp_slots=vec![String::new();slots];
    let mut patches=BTreeMap::new();
    let mut vertex=false;
    let mut textures=0u8;
    for i in 0..slots+1+texture_count {
        let a=data+0x40+16*i;
        let (slot,bytes_ty,kind)=(usize::from(p.u16(a)?),p.u16(a+4)?,p.u16(a+6)?);
        match kind {
            1=>{
                ensure!(!vertex && slot==256 && bytes_ty==64 &&
                    text(p,p.ptr(a+8)?)?=="PpScreenMatrix" &&
                    text(p,p.ptr(a+12)?)?=="g_postProcessingScreenMat","UC1 motion VP matrix");
                vertex=true;
            },
            0x101=>{
                ensure!(slot<slots && bytes_ty==16 && fp_slots[slot].is_empty(),"UC1 motion FP slot shape");
                let key=text(p,p.ptr(a+8)?)?;
                let name=text(p,p.ptr(a+12)?)?;
                ensure!(key.starts_with("Pp")&&name.starts_with("g_"),"UC1 motion FP named source");
                fp_slots[slot]=format!("{key}:{name}");
                let at=fp+p.u32(fp+24+slot*4)? as usize;
                let n=usize::from(p.u16(at)?);
                ensure!((1..=32).contains(&n),"UC1 motion FP constant relocation count");
                for j in 0..n {
                    let pc=16*usize::from(p.u16(at+2+2*j)?);
                    ensure!(pc>=16 && pc+16<=bytes && patches.insert(pc,slot).is_none(),"UC1 motion FP relocation extent");
                }
            },
            0x202=>{
                ensure!(slot<expected_taps.len() && expected_taps[slot]>0 && textures&(1<<slot)==0
                    && p.u32(a+8)?==0,"UC1 motion original sampler source");
                textures|=1<<slot;
            },
            _=>anyhow::bail!("unexpected UC1 motion program binding {kind:#x}"),
        }
    }
    ensure!(vertex && textures.count_ones() as usize==texture_count && fp_slots.iter().all(|n|!n.is_empty()),"missing original motion resources");
    let mut wgsl=String::from(r#"
struct VertexConstants { projection:mat4x4<f32> };
struct PixelConstants { slot:array<vec4<f32>,19> };
struct Varyings { @builtin(position) position:vec4f, @location(0) uv:vec4f };
@group(0) @binding(0) var<uniform> vc:VertexConstants;
@group(1) @binding(0) var<uniform> fc:PixelConstants;
"#);
    for unit in 0..expected_taps.len(){
        if textures&(1<<unit)!=0 {
            writeln!(wgsl,"@group(1) @binding({}) var input{unit}:texture_2d<f32>;",1+2*unit)?;
            writeln!(wgsl,"@group(1) @binding({}) var sample{unit}:sampler;",2+2*unit)?;
        }
    }
    wgsl.push_str(r#"
@vertex fn vs_main(@location(1) uv:vec2f)->Varyings {
    var r:array<vec4f,64>;var o:array<vec4f,16>;
    let rows=transpose(vc.projection);
    let c256=rows[0];let c257=rows[1];let c467=vec4f(1.,0.,0.,0.);
"#);
    crate::water_program::emit_water_vertex_ops(p,vb,5,&mut wgsl)?;
    wgsl.push_str(r#"return Varyings(o[0],o[7]);}
@fragment fn fs_main(i:Varyings)->@location(0) vec4f {
    var r:array<vec4f,64>;var h:array<vec4f,64>;var cc=vec4f(0.);
"#);
    let mut at=0;
    let mut decoded=0;
    let mut touched=0;
    let mut taps=[0u16;6];
    let mut fences=0;
    let mut branch_end=None;
    let mut branches=0;
    while at<bytes {
        let pc=at;
        if branch_end==Some(pc) {
            wgsl.push_str("}\n");
            branch_end=None;
        }
        let [dst,a,b,c]=[0,4,8,12].map(|i|p.u32(fb+pc+i).map(|w|w.rotate_left(16)));
        let (dst,a,b,c)=(dst?,a?,b?,c?);
        let operands=[a,b,c];
        let opcode=((dst>>24)&63)|((b>>31)<<6);
        at+=16;
        decoded+=1;
        if opcode>=0x40 {
            // The gather's IFE branches around the entire expensive
            // bank when the history radius is not positive. Else=end
            // for this single verified branch. The targets are in u32
            // words, not instruction indexes.
            ensure!(selector==0x64 && pc==0x60 &&
                [dst,a,b,c]==[0x4240_0000,0x0010_0000,0x8000_02cc,0x0000_02cc] &&
                branch_end.is_none(),"unrecognized stock motion FP branch");
            branch_end=Some((c as usize)*4);
            branches+=1;
            wgsl.push_str("if cc.x>0. {\n");
            continue;
        }
        let literal=if operands.iter().any(|w|w&3==2){
            ensure!(at+16<=bytes,"UC1 motion FP inline extent");
            let expr=if let Some(slot)=patches.get(&at){
                touched+=1;
                format!("fc.slot[{slot}]")
            }else{
                let mut lanes=[0.;4];
                for (i,lane) in lanes.iter_mut().enumerate(){*lane=f32::from_bits(p.u32(fb+at+4*i)?.rotate_left(16));}
                ensure!(lanes.iter().all(|v|v.is_finite()),"UC1 motion FP inline value");
                format!("vec4f({:?},{:?},{:?},{:?})",lanes[0],lanes[1],lanes[2],lanes[3])
            };
            at+=16;
            expr
        }else{String::new()};
        if opcode==0x3d {
            // Stock FENCT has no value/output. The corresponding texture
            // wait is implicit in the translated WGSL register dataflow.
            ensure!([dst,a,b,c]==[0x7d00_1e7e,0x1c9d_c800,0x0001_c800,0x0001_c800],
                "unexpected native motion texture fence");
            fences+=1;
            continue;
        }
        use crate::water_program::{store_water_fp,water_fp_expression,water_fp_source};
        let src=|j|water_fp_source(operands[j],dst,j,&literal,|k|{
            ensure!(k==4,"unexpected UC1 motion FP interpolant {k}");Ok("i.uv".into())
        });
        let unit=((dst>>17)&15) as u8;
        let x=src(0)?;
        let expr=if opcode==0x0a {
            // SLT. Here this writes the history-radius condition code.
            format!("select(vec4f(0.),vec4f(1.),{x}<{})",src(1)?)
        }else{
            water_fp_expression(opcode,unit,&x,src,|u,coord|{
                ensure!(usize::from(u)<taps.len() && (textures&(1<<u))!=0 &&
                    (!matches!(selector,0x60|0x61) || (pc==0x20 && u==0)),"unexpected UC1 motion FP input");
                taps[u as usize]+=1;
                Ok(format!("textureSampleLevel(input{u},sample{u},({coord}).xy,0.)"))
            })?
        };
        store_water_fp(&mut wgsl,expr,pc,[dst,a,b,c])?;
        if dst&1!=0{
            ensure!(dst==end,"UC1 motion pass return lanes");
            break;
        }
    }
    ensure!((at,decoded,touched,taps,fences,branches,branch_end)==
        (bytes,count,patches.len(),expected_taps,expected_fences,usize::from(selector==0x64),None),
        "incomplete UC1 motion translation ({name}: taps {taps:?}, fences {fences}, branches {branches})");
    // Producers only write coordinates. The history merge/copy and final
    // gather have additional output lanes; carry them without reinterpretation.
    writeln!(wgsl,"return {};}}",if matches!(selector,0x60|0x61){"vec4f(h[0].xy,0.,1.)"}else{"h[0]"})?;
    Ok(MotionPass{selector,name,textures,taps,shader:wgsl,slots:fp_slots,bytecode_bytes:bytes,instructions:decoded})
}

/// Section seven in the retail render-settings program starts at +0x270
/// and contains the 15 named `mb-*` scalars at member offsets
/// +0x144..+0x17c. 0x16d9c4 reads the per-camera DC source and
/// 0x16da08 publishes into 0x10513010. The normal path reads the
/// resulting values at 0x4ab1a4..0x4ab464.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct MotionProfile {
    pub translation: [f32;2],
    pub rotation_degrees: [f32;2],
    pub pixel_radius: [f32;2],
    pub normal_distance: [[f32;2];2],
    pub intensity: f32,
    pub chase_distance: [[f32;2];2],
}

pub(crate) fn profile(dc:&crate::dc::Dc,id:u32)->Result<Option<MotionProfile>> {
    if crate::render_settings::read_uc1_lighting(dc,id)?.is_none(){return Ok(None);}
    let a=dc.symbols[&id];
    let mut original=[0.;15];
    for (index,v) in original.iter_mut().enumerate(){*v=dc.mem.f32(a+0x3b4+4*index as u32)?;}
    if original.iter().any(|v|!v.is_finite()){return Ok(None);}
    let [p0,p1,a0,a1,r0,r1,n0,n1,f0,f1,intensity,cn0,cn1,cf0,cf1]=original;
    Ok(Some(MotionProfile{translation:[p0,p1],rotation_degrees:[a0,a1],pixel_radius:[r0,r1],
        normal_distance:[[n0,n1],[f0,f1]],intensity,chase_distance:[[cn0,cn1],[cf0,cf1]]}))
}

impl MotionProfile {
    pub(crate) fn blend(self,next:Self,t:f32)->Self {
        let x=|a:f32,b:f32|a.mul_add(1.-t,b*t);
        let p=|a:[f32;2],b:[f32;2]|[x(a[0],b[0]),x(a[1],b[1])];
        Self{translation:p(self.translation,next.translation),
            rotation_degrees:p(self.rotation_degrees,next.rotation_degrees),
            pixel_radius:p(self.pixel_radius,next.pixel_radius),
            normal_distance:std::array::from_fn(|i|p(self.normal_distance[i],next.normal_distance[i])),
            intensity:x(self.intensity,next.intensity),
            chase_distance:std::array::from_fn(|i|p(self.chase_distance[i],next.chase_distance[i]))}
    }

    /// Authored ordinary-camera gating, not the explicit chase/radial
    /// branch. Input translation is the distance between the two
    /// original frame eyes; input angle is their forward-vector dot.
    /// Normal roll-only effects/alternate camera owners are not guessed.
    pub(crate) fn normal(&self,translation_m:f32,direction_dot:f32)->Option<([f32;4],[f32;4])> {
        if self.intensity<=0. || !translation_m.is_finite() || !direction_dot.is_finite(){return None;}
        let [t0,t1]=self.translation;
        // The native thresholds are converted to cosine before differencing.
        let [a0,a1]=self.rotation_degrees.map(|a|(a*f32::from_bits(0x3c8e_fa35)).cos());
        if t0==t1 || a0==a1 || self.pixel_radius[0]==self.pixel_radius[1]{return None;}
        let p=((translation_m-t0)/(t1-t0)).clamp(0.,1.);
        let a=((direction_dot-a0)/(a1-a0)).clamp(0.,1.);
        let weight=(p+a).min(1.)*self.intensity;
        if !weight.is_finite() || weight<=0.{return None;}
        let [r0,r1]=self.pixel_radius;
        let [[n0,n1],[f0,f1]]=self.normal_distance;
        // The explicitly equal near/far lanes choose .01 on the PPU.
        const EQUAL_RANGE: f32=f32::from_bits(0x3c23_d70a);
        let ns=if n0==n1{EQUAL_RANGE}else{1./(n0-n1)};
        let fs=if f0==f1{EQUAL_RANGE}else{1./(f1-f0)};
        let info=[weight,1./(r1-r0),r0/(r0-r1),0.];
        let range=[ns,fs,-n1*ns,-f0*fs];
        info.iter().chain(&range).all(|v|v.is_finite()).then_some((info,range))
    }
}

#[cfg(all(test,unix))]
#[test]
#[ignore = "requires installed retail DC settings and original EBOOT.elf"]
fn uc1_motion_retail_presets_and_normal_packet_publishers()->Result<()> {
    use crate::dc::{Dc,sid};
    use std::os::unix::fs::FileExt;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc=Dc::default();
    let standard=sid("render-settings");let cutscenes=sid("render-settings-cutscene");
    for (module,path) in [(standard,"render-settings.bin"),(cutscenes,"render-settings-cutscene.bin")]{
        dc.load(module,&std::fs::read(disc.join("dc1").join(path))?)?;
    }
    let m=&dc.mem;
    let schema=dc.symbols[&sid("*render-setting-menu-entries*")];
    let group=m.u32(schema+28)?;
    let table=m.u32(group+8)?;
    let names=["mb-diff-start-distance","mb-diff-end-distance","mb-diff-start-angle","mb-diff-end-angle",
        "mb-pixel-start-radius","mb-pixel-end-radius","mb-near-start","mb-near-end","mb-far-start","mb-far-end",
        "mb-intensity","mb-near-start-chase","mb-near-end-chase","mb-far-start-chase","mb-far-end-chase"];
    for (i,want) in names.iter().enumerate(){
        let field=0x144+4*i as u32;
        let mut matching=(0..m.u32(group+4)?).map(|j|table+28*j)
            .filter(|a|m.u32(*a+4).ok()==Some(field));
        let a=matching.next().context("named original render-setting member")?;
        assert!(matching.next().is_none());assert_eq!(&m.cstr(m.u32(a)?)?,want);
    }
    for (module,expected) in [(standard,(285,0)),(cutscenes,(1053,25))] {
        let mut total=0;let mut enabled=0;
        for &(name,_) in &dc.module(module).context("loaded retail source")?.entries {
            if let Some(row)=profile(&dc,name)?{total+=1;enabled+=usize::from(row.intensity>0.);}
        }
        assert_eq!((total,enabled),expected);
    }
    let dive=profile(&dc,sid("*dive-boat-og-level-01*"))?.unwrap();
    assert_eq!(dive.intensity,0.);
    assert!(dive.normal(100.,0.).is_none());
    let actual=profile(&dc,sid("*5a-island-arrival-1-0184-200-fullblur*"))?.unwrap();
    assert!(actual.normal(0.,1.).is_none());
    let (m,r)=actual.normal(10.,1.).unwrap();
    assert_eq!(m,[0.5,0.25,-0.25,0.]);
    assert_eq!(r,[-10.,0.2,1.,-1.]);
    assert_eq!(actual.normal(20.,1.).unwrap().0[0],1.);
    assert!(actual.normal(0.,(2f32.to_radians()).cos()).unwrap().0[0]>0.3);
    assert_eq!(dive.blend(actual,0.5).intensity,0.5);
    // Re-read the retail instructions and exports, rather than treating
    // the named fixture alone as proof that the same numbers gate a draw.
    let elf=std::fs::File::open(disc.join("../../EBOOT.elf"))?;
    let word=|a:u64|->Result<u32>{let mut b=[0;4];elf.read_exact_at(&mut b,
        if a>=0x100a_0000{a-0x100a_0000+0x86_0000}else{a-0x1_0000})?;Ok(u32::from_be_bytes(b))};
    for (a,v) in [(0x16d9c4,0x3ad5_0270),(0x16da08,0x7c74_1a14),
        (0x4ab2ac,0xc15d_03dc),(0x4ab33c,0xefed_02b2),(0x4ab344,0x409d_f7a8),
        (0x4ab3c8,0x7c00_39ce),(0x4ab464,0x7c00_39ce),
        (0x100ae130,0x87),(0x100ae138,0x88),(0x100ae140,0x89),(0x100ae148,0x8a),(0x100ae150,0x8b),
        (0x100af1ec,0x1f0),(0x100af208,0x200)]{
        assert_eq!(word(a)?,v,"native post path at {a:#x}");
    }
    Ok(())
}

#[derive(Clone,Copy,Debug)]
pub(crate) struct MotionCamera {
    /// Same world origin as the selected gameplay/cutscene scene.
    pub eye:glam::Vec3,
    pub forward:glam::Vec3,
    pub view_from_world:glam::Mat4,
    pub clip_from_view:glam::Mat4,
}

/// Ordinary-camera GPU packet in local `0x60` FP constant-slot order.
/// PPU 0x4aac70..0x4aaed8 publishes the screen-depth and view-world row
/// pairs. The original positive W basis is mapped to WGPU camera -Z,
/// without changing the shader's original three-dot-product order.
pub(crate) fn normal_packet(profile:&MotionProfile,current:MotionCamera,previous:MotionCamera,
    size:[u32;2])->Option<[[f32;4];10]>
{
    use glam::{Mat4,Vec4};
    if size.contains(&0){return None;}
    let p=current.clip_from_view;
    let previous_p=previous.clip_from_view;
    if !p.is_finite() || !previous_p.is_finite() ||
        !current.view_from_world.is_finite() || !previous.view_from_world.is_finite() ||
        p.z_axis.w != -1. || p.w_axis.w != 0. || previous_p.z_axis.w != -1. || previous_p.w_axis.w != 0. ||
        p.x_axis.x==0. || p.y_axis.y==0.{return None;}
    let (info,range)=profile.normal(current.eye.distance(previous.eye),
        current.forward.dot(previous.forward))?;
    let world_rows=(current.view_from_world.inverse() * Mat4::from_diagonal(
        Vec4::new(1./p.x_axis.x,1./p.y_axis.y,-1.,1.))).transpose().to_cols_array_2d();
    let prev_rows=(previous_p * previous.view_from_world).transpose().to_cols_array_2d();
    let [w,h]=size.map(|x|x as f32);
    let packed=[
        [-p.z_axis.z,p.w_axis.z,1./p.x_axis.x,1./p.y_axis.y],
        world_rows[0],world_rows[1],world_rows[2],
        prev_rows[0],prev_rows[1],prev_rows[3],
        [1./w,1./h,w,h],info,range,
    ];
    packed.iter().flatten().all(|x|x.is_finite()).then_some(packed)
}

#[test]
fn uc1_motion_packet_reprojects_current_depth_to_previous_camera() {
    use glam::{Mat4,Vec3,Vec4};
    let profile=MotionProfile{translation:[0.,20.],rotation_degrees:[1.,3.],intensity:1.,
        pixel_radius:[1.,5.],normal_distance:[[0.,0.1],[5.,10.]],chase_distance:[[5.,7.],[10.,15.]]};
    let projection=Mat4::perspective_rh(0.93,1.5,0.35,400.);
    let camera=|eye:Vec3|MotionCamera{eye,forward:-Vec3::Z,
        view_from_world:Mat4::look_at_rh(eye,eye-Vec3::Z,Vec3::Y),clip_from_view:projection};
    let a=camera(Vec3::new(8.,-1.5,26.));let b=camera(Vec3::new(9.,-0.5,26.));
    assert!(normal_packet(&profile,a,a,[1280,720]).is_none(),"first/stationary frame is not fed stale history");
    assert!(normal_packet(&profile,a,b,[0,720]).is_none());
    let packed=normal_packet(&profile,a,b,[1280,720]).unwrap();
    for point in [Vec4::new(6.2,0.125,10.5,1.),Vec4::new(-1.3,2.6,-37.,1.)] {
        let cur=projection*a.view_from_world*point;
        let [ndc_x,ndc_y,ndc_z,_]=(cur/cur.w).to_array();
        let w=packed[0][1]/(ndc_z-packed[0][0]);
        let q=Vec4::new(ndc_x*w,ndc_y*w,w,1.);
        let dot=|i:usize,v|Vec4::from_array(packed[i]).dot(v);
        let world=Vec4::new(dot(1,q),dot(2,q),dot(3,q),1.);
        let expected=projection*b.view_from_world*point;
        let prev=[dot(4,world)/dot(6,world),dot(5,world)/dot(6,world)];
        assert!(world.abs_diff_eq(point,0.0005),"{world:?} != {point:?}");
        assert!((prev[0]-expected.x/expected.w).abs()<0.00001);
        assert!((prev[1]-expected.y/expected.w).abs()<0.00001);
    }
}

/// Keeps one previous camera for the ordinary motion pass. Even when
/// intensity is zero, the stock 0x4aaaf0 path keeps its latest camera
/// in the history bank. Re-rendering one game clock sample must not
/// substitute that camera for the actual previous one.
#[derive(Default)]
pub(crate) struct NormalHistory {
    latest:Option<(u64,u64,MotionCamera)>,
    previous:Option<MotionCamera>,
}

impl NormalHistory {
    pub(crate) fn sample(&mut self,owner:u64,clock:u64,camera:MotionCamera)->Option<MotionCamera>{
        if !camera.eye.is_finite() || !camera.forward.is_finite() ||
            !camera.view_from_world.is_finite() || !camera.clip_from_view.is_finite()
        {
            *self=Self::default();
            return None;
        }
        if let Some((current_owner,current_clock,latest))=self.latest
            && current_owner==owner && clock>=current_clock
        {
            if clock>current_clock{
                self.previous=Some(latest);
                self.latest=Some((owner,clock,camera));
            }
        }else{
            self.previous=None;
            self.latest=Some((owner,clock,camera));
        }
        self.previous
    }
}

#[test]
fn uc1_motion_history_tracks_new_game_ticks_and_resets_when_camera_changes_owner() {
    use glam::{Mat4,Vec3};
    let camera=|x|MotionCamera{eye:Vec3::new(x,0.,0.),forward:Vec3::NEG_Z,
        view_from_world:Mat4::from_translation(Vec3::new(-x,0.,0.)),clip_from_view:Mat4::IDENTITY};
    let mut history=NormalHistory::default();
    assert!(history.sample(1,50,camera(0.)).is_none());
    assert_eq!(history.sample(1,51,camera(1.)).unwrap().eye.x,0.);
    assert_eq!(history.sample(1,51,camera(100.)).unwrap().eye.x,0.);
    assert_eq!(history.sample(1,52,camera(2.)).unwrap().eye.x,1.);
    assert!(history.sample(2,52,camera(20.)).is_none());
    assert_eq!(history.sample(2,53,camera(21.)).unwrap().eye.x,20.);
    assert!(history.sample(2,0,camera(0.)).is_none());
    assert!(history.sample(2,1,camera(f32::NAN)).is_none());
    assert!(history.sample(2,2,camera(5.)).is_none());
}
