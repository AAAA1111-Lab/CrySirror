// SPDX-License-Identifier: MPL-2.0
//! Exact retail UC1 upper Temple wall/pillar normal and light-buffer inputs.
//! Do not infer a point-light shadow map from the sunlight bindings: the
//! post package stores independent cell and shadow-volume programs.
use anyhow::{Context,Result,ensure};
use crate::mesh::Loaded;

const NORMAL:&str="g_fSpecularScale_fSpecularExponentMax_fMetalness";

#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct TempleStoneLight {
    /// Original normal pass T0 coverage, T1 base and T2 secondary AG.
    pub(crate) normal_inputs:[u32;3],
    pub(crate) softness:f32,
    pub(crate) mask_power:f32,
    pub(crate) uv_scale:f32,
    pub(crate) specular_scale:f32,
    pub(crate) specular_exponent:f32,
    /// Original color pass T4 and T5 use different UV scale and register lanes.
    pub(crate) specular_masks:[u32;2],
}

fn text(p:&Loaded,at:usize)->Result<&str>{
    let b=p.data.get(at..).context("UC1 Temple material binding")?;
    let len=b.iter().take(192).position(|x|*x==0).context("UC1 Temple material binding text")?;
    Ok(std::str::from_utf8(&b[..len])?)
}
fn material_table(p:&Loaded)->Result<usize>{
    Ok(p.directory.items.iter().find(|x|x.kind=="MATERIAL_TABLE_1")
        .context("retail UC1 material table")?.payload_offset as usize)
}
fn pass(p:&Loaded,t:usize,m:usize,ordinal:usize)->Result<Option<(usize,usize)>>{
    if p.u32(m+12)? as usize<=ordinal {return Ok(None)}
    let record=p.ptr(p.ptr(m+16)?+4*ordinal)?;
    if p.u32(record+12)?!=0x12345 || p.u32(record+8)?!=1{return Ok(None)}
    let data=p.ptr(p.ptr(record+16)?)?;
    let index=p.u32(data)? as usize;
    if index>=p.u32(t+8)? as usize{return Ok(None)}
    Ok(Some((data,p.ptr(p.ptr(t+28)?+24*index+20)?)))
}
fn fp_hash(p:&Loaded,fp:usize)->Result<u64>{
    let at=fp+p.u32(fp+16)? as usize;
    Ok(p.data.get(at..at+p.u32(fp)? as usize).context("UC1 Temple FP program")?
        .iter().fold(0xcbf29ce484222325u64,|h,u|(h^u64::from(*u)).wrapping_mul(0x100000001b3)))
}
fn bindings(p:&Loaded,d:usize)->Result<std::ops::Range<usize>>{
    let count=p.u32(d+16)? as usize;ensure!(count<=256,"UC1 Temple pass binding extent");
    Ok(d+0x40..d+0x40+16*count)
}
fn float_binding<const N:usize>(p:&Loaded,d:usize,name:&str)->Result<[f32;N]>{
    let mut out=None;
    for row in bindings(p,d)?.step_by(16){
        if p.u16(row+6)?!=0x102 || text(p,p.ptr(row+12)?)?!=name {continue}
        ensure!(out.is_none() && usize::from(p.u16(row+4)?)>=4*N,"UC1 Temple authored constant {name}");
        let at=p.ptr(row+8)?;
        let mut v=[0.;N];
        for (i,x) in v.iter_mut().enumerate(){*x=p.f32(at+4*i)?;ensure!(x.is_finite(),"UC1 Temple finite constant {name}");}
        out=Some(v);
    }
    out.with_context(||format!("missing UC1 Temple constant {name}"))
}
fn texture(p:&Loaded,d:usize,unit:u16)->Result<u32>{
    let mut out=None;
    for row in bindings(p,d)?.step_by(16){
        if p.u16(row+6)?!=0x202 || p.u16(row)?!=unit {continue}
        ensure!(out.is_none(),"duplicate UC1 Temple texture T{unit}");
        out=Some(p.u32(p.ptr(p.ptr(row+12)?)?)?);
    }
    out.with_context(||format!("missing UC1 Temple texture T{unit}"))
}
fn global(p:&Loaded,d:usize,u:u16,name:&str)->Result<bool>{
    for row in bindings(p,d)?.step_by(16){
        if p.u16(row+6)?==0x201 && p.u16(row)?==u && text(p,p.ptr(row+8)?)?==name{
            return Ok(true)
        }
    }
    Ok(false)
}
impl TempleStoneLight {
    pub(crate) fn read(p:&Loaded,m:usize)->Result<Option<Self>>{
        let t=material_table(p)?;
        let (Some((normal,n_fp)),Some((color,c_fp)))=(pass(p,t,m,3)?,pass(p,t,m,7)?)
            else{return Ok(None)};
        if p.u32(n_fp)?!=736 || p.u32(c_fp)?!=1920 ||
            fp_hash(p,n_fp)?!=0x8ccd_c7ff_4030_d586 || fp_hash(p,c_fp)?!=0x602b_c5c7_c779_e77f
        {return Ok(None)}
        ensure!(global(p,color,12,"WorldNormalMapSampler")?
            && global(p,color,13,"FullScreenDiffuseLightSampler")?
            && global(p,color,14,"FullScreenSpecularLightSampler")?,"UC1 Temple stone resolve must own all three stock buffers");
        let [specular_scale,specular_exponent,metalness]=float_binding(p,normal,NORMAL)?;
        let [s,e,m]=float_binding(p,color,NORMAL)?;
        ensure!([s,e,m]==[specular_scale,specular_exponent,metalness] &&
            metalness==0. && specular_scale>=0. && specular_exponent>0.,"UC1 original nonmetal stone constants");
        let [softness,mask_power]=float_binding(p,normal,"g_fBlendSoftness_fBlendOffset")?;
        let [uv_scale]=float_binding(p,normal,"g_fBlendUvScale")?;
        ensure!(softness>0. && mask_power>0. && uv_scale>0.,"UC1 original paired normal blend");
        Ok(Some(Self{normal_inputs:[texture(p,normal,0)?,texture(p,normal,1)?,texture(p,normal,2)?],
            softness,mask_power,uv_scale,specular_scale,specular_exponent,specular_masks:[texture(p,color,4)?,texture(p,color,5)?]}))
    }

    /// Normal FP +0x200..+0x230; post 0x3e +0x0f0/+0x1a0
    /// inverts it after the real intermediate UNORM8 write. The GPU receiver
    /// still must preserve alpha; this function is a pure register oracle.
    pub(crate) fn decoded_specular_exponent(self)->f32 {
        let tile=((0.25+self.specular_exponent.log2()/8.).clamp(0.,1.)*255.).round()/255.;
        (8.*tile-2.).exp2()
    }
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="installed upper Temple stone material, world normal, and sphere light programs"]
fn uc1_upper_temple_native_stone_owns_exact_normals_and_separate_light_targets()->Result<()>{
    use crysirror_core::vfs::VfsProvider as _;
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let archive=crate::adapter::tests::installed_archive_at(&disc,"uc1-stock-temple-point-receivers","pak19.psarc")?;
    let room_source=archive.open("temple-1.pak")?;
    let room=Loaded::read(room_source.as_ref(),128<<20)?;
    let post=Loaded::read(archive.open("post.pak")?.as_ref(),128<<20)?;
    let pm=material_table(&post)?;
    let mat=post.ptr(post.ptr(pm+32)?)?;
    let (cell,cell_fp)=pass(&post,pm,mat,0x3e)?.context("original one-light cell pass")?;
    let (shadow,shadow_fp)=pass(&post,pm,mat,0x57)?.context("original shadowed sphere pass")?;
    assert_eq!((post.u32(cell_fp)?,fp_hash(&post,cell_fp)?),(832,0x6227_2e74_12b3_7bb4));
    assert_eq!((post.u32(shadow_fp)?,fp_hash(&post,shadow_fp)?),(1744,0xef41_f262_4a18_5028));
    assert!(global(&post,cell,2,"PostLightFalloffSampler")? && global(&post,shadow,5,"PostLightFalloffSampler")?);
    let t=material_table(&room)?;
    let mut pillar=None;
    let mut nearby_wall=None;
    for k in 0..room.u32(t+12)? as usize{
        let m=room.ptr(room.ptr(t+32)?+4*k)?;
        let name=text(&room,room.ptr(m)?)?;
        if name.ends_with("/tmpl1-pillarcarvings-01/Default"){
            pillar=TempleStoneLight::read(&room,m)?;
        }
        if name.ends_with("/tmpl1-plainstonewall-cracks-blend-streaks-moss-02/Default"){
            nearby_wall=TempleStoneLight::read(&room,m)?;
        }
        if name.contains("spiderweb") {assert!(TempleStoneLight::read(&room,m)?.is_none());}
    }
    let pillar=pillar.context("exact native upper Temple pillar")?;
    let wall=nearby_wall.context("exact native upper Temple cracked wall")?;
    assert_eq!(pillar.normal_inputs,[0x4d51_879d,0x3079_0486,0x0368_8c05]);
    assert_eq!(pillar.specular_masks,[0xa635_d217,0xd66d_a5bc]);
    assert_eq!((pillar.softness,pillar.uv_scale,pillar.specular_scale,pillar.specular_exponent),(0.1,1.,1.2,21.));
    assert_eq!((wall.softness,wall.uv_scale,wall.specular_scale,wall.specular_exponent),(0.28,2.,1.2,21.));
    assert_ne!(wall.normal_inputs,pillar.normal_inputs);
    let mut draws=crate::scene::meshes_of(&room,&room.directory)?;
    draws.retain(|mesh|!mesh.instances.is_empty() && mesh.groups.iter().any(|g|{
        g.material.name.ends_with("/tmpl1-pillarcarvings-01/Default")
            || g.material.name.ends_with("/tmpl1-plainstonewall-cracks-blend-streaks-moss-02/Default")
    }));
    for mesh in &mut draws {mesh.groups.retain(|g|g.material.uc1_temple_stone_light.is_some());}
    let glb=crate::scene::document("temple-1-native-light-proof",&draws,room_source.as_ref(),&room.directory,512)?.to_glb()?;
    let host=crysirror_asset::pbr::load_geometry(&glb,|_|anyhow::bail!("original room assets must be embedded"))?;
    let bindings=host.materials.iter().filter_map(|m|m.temple_stone_normal).collect::<Vec<_>>();
    assert!(bindings.contains(&[pillar.softness,pillar.uv_scale]) && bindings.contains(&[wall.softness,wall.uv_scale]),
        "real stone draws did not supply both original tangent frames: {bindings:?}");
    let exponent=pillar.decoded_specular_exponent();
    assert!((exponent-21.).abs()<0.24);
    eprintln!("Temple pillar and cracked wall source verified: paired AG normals, differing authored texture IDs/UV, T13 diffuse/T14 specular, exponent 21→{exponent:.4}; stock shadow-volume is a distinct pass");
    Ok(())
}
