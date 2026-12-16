// SPDX-License-Identifier: MPL-2.0
// Two independent depth controls. Spread the NEAR footprint across the focal
// boundary before taking the greater of near and local far defocus. The output
// is scene-referred HDR: no bloom threshold, transfer curve, UI or exposure.
struct CameraDof {
    planes: vec4<f32>,
    strengths: vec4<f32>,
    projection: vec4<f32>,
    kernel: array<vec4<f32>,3>,
}
@group(0) @binding(0) var<uniform> optics: CameraDof;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var scene_depth: texture_depth_2d;
@group(0) @binding(3) var original: texture_2d<f32>;
fn edge(p: vec2<i32>) -> vec2<i32> {
    return clamp(p, vec2<i32>(0), vec2<i32>(textureDimensions(source))-1);
}
fn linear_depth(p:vec2<i32>)->f32{
    let z=textureLoad(scene_depth,edge(p),0);
    let m=optics.projection;
    return (m.y-z*m.w)/(m.x-z*m.z);
}
// Signed circle of confusion in output pixels. Keep a sharp occluder
// out of the background gather and never sample the other side of focus.
fn signed_coc(p:vec2<i32>)->f32{
    let r=(1.-optics.planes.x/max(linear_depth(p),1e-6))*optics.strengths.z;
    return clamp(r,-optics.strengths.w,optics.strengths.w);
}
fn lens(p:vec2<i32>)->vec4<f32>{
    let center=textureLoad(source,p,0);
    let coc=signed_coc(p);
    let radius=abs(coc);
    // PPv2 composites far defocus over the full-resolution source.
    // Below two pixels there is no background contribution to gather.
    let amount=select(1.,smoothstep(2.,4.,radius),coc>0.);
    if radius<=0.5 || amount==0. {return center;}
    // Integrate the disk directly, not its square bounding box. Resolve
    // common small footprints per texel, cap large apertures at a 9x9 grid.
    let extent=min(4,i32(radius+0.5));
    let stride=max(1.,radius*0.25);
    var weight=1.;
    var rgb=center.rgb;
    for(var y= -extent;y<=extent;y++){
        for(var x= -extent;x<=extent;x++){
            let delta=round(vec2<f32>(f32(x),f32(y))*stride);
            let distance=length(delta);
            if distance==0. || distance>=radius+0.5 {continue;}
            let q=edge(p+vec2<i32>(delta));
            let other=signed_coc(q)*sign(coc);
            let coverage=clamp(min(radius,other)+0.5-distance,0.,1.);
            rgb+=textureLoad(source,q,0).rgb*coverage;
            weight+=coverage;
        }
    }
    return vec4<f32>(mix(center.rgb,rgb/weight,amount),center.a);
}
fn blur_amount(p:vec2<i32>)->vec2<f32>{
    let view_depth=linear_depth(p);
    let n_sp=optics.planes.x-optics.planes.y;
    let f_sp=optics.planes.w-optics.planes.z;
    let near=select(0.,clamp((view_depth-optics.planes.y)/n_sp,0.,1.),abs(n_sp)>1e-8);
    let far=select(0.,clamp((view_depth-optics.planes.z)/f_sp,0.,1.),abs(f_sp)>1e-8);
    return vec2<f32>(near,far)*optics.strengths.xy;
}
fn sample_rgb(p:vec2<i32>,axis:vec2<i32>,coc:f32)->vec3<f32>{
    let center=textureLoad(source,p,0).rgb;
    let threshold=optics.kernel[0].x*(1.-coc);
    var sum=optics.kernel[0].x*coc;
    if sum<1e-6 {return center;}
    var col=center*sum;
    for(var k=1u;k<=8u;k++){
        let w=max(optics.kernel[k/4u][k%4u]-threshold,0.);
        if w>0. {
            let d=axis*i32(k);
            col+=(textureLoad(source,edge(p-d),0).rgb+textureLoad(source,edge(p+d),0).rgb)*w;
            sum+=2.*w;
        }
    }
    return col/sum;
}
@fragment fn fs_horizontal(i:FsOut)->@location(0) vec4<f32>{
    let p=vec2<i32>(i.clip.xy);
    if optics.strengths.z>0. {return lens(p);}
    let c=blur_amount(p);
    var sum=c.x;
    if optics.strengths.x>0. {
        for(var j=1;j<=8;j++){
            let d=vec2<i32>(j,0);sum+=blur_amount(p-d).x+blur_amount(p+d).x;
        }
    }
    let n=sum/17.;
    return vec4<f32>(sample_rgb(p,vec2<i32>(1,0),max(n,c.y)),n);
}
@fragment fn fs_vertical(i:FsOut)->@location(0) vec4<f32>{
    let p=vec2<i32>(i.clip.xy);
    let f=blur_amount(p).y;
    var sum=textureLoad(source,p,0).a;
    if optics.strengths.x>0. {
        for(var j=1;j<=8;j++){
            let d=vec2<i32>(0,j);sum+=textureLoad(source,edge(p-d),0).a+textureLoad(source,edge(p+d),0).a;
        }
    }
    return vec4<f32>(sample_rgb(p,vec2<i32>(0,1),max(sum/17.,f)),textureLoad(original,p,0).a);
}
