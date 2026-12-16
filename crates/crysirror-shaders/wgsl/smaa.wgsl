// SPDX-License-Identifier: MPL-2.0
// SMAA 1x, orthogonal pattern search. Walking one texel at a time avoids
// the second LUT used to reverse a bilinear two-texel search. Channels:
// RG = north boundary, BA = west boundary, each split between the two sides.
@group(0) @binding(0) var pixels: texture_2d<f32>;
@group(0) @binding(1) var lookup: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;
override preset: u32 = 1u;
const X=vec2<i32>(1,0);
const Y=vec2<i32>(0,1);
fn read(p:vec2<i32>)->vec4<f32>{
    return textureLoad(pixels,clamp(p,vec2<i32>(0),vec2<i32>(textureDimensions(pixels))-1),0);
}
fn luma(p:vec2<i32>)->f32{
    return dot(sqrt(max(read(p).rgb,vec3<f32>(0.))),vec3<f32>(0.2126,0.7152,0.0722));
}
@fragment fn fs_edges(i:FsOut)->@location(0) vec2<f32>{
    let p=vec2<i32>(i.clip.xy);
    let c=luma(p);
    let neighbors=vec2<f32>(luma(p-X),luma(p-Y));
    let delta=abs(c-neighbors);
    let threshold=array<f32,3>(0.15,0.1,0.05)[preset];
    if max(delta.x,delta.y)<threshold {return vec2<f32>(0.);}
    let other=abs(c-vec2<f32>(luma(p+X),luma(p+Y)));
    let outer=abs(neighbors-vec2<f32>(luma(p-X*2),luma(p-Y*2)));
    let local=max(delta,max(other,outer));
    return step(vec2<f32>(max(threshold,0.5*max(local.x,local.y))),delta);
}
fn edge_at(p:vec2<i32>,axis:u32)->f32{
    if any(p<vec2<i32>(0)) || any(p>=vec2<i32>(textureDimensions(pixels))) {return 0.;}
    return textureLoad(pixels,p,0)[axis];
}
fn cross_code(p:vec2<i32>,normal:vec2<i32>,axis:u32)->f32{
    return edge_at(p-normal,axis)+3.*edge_at(p,axis);
}
fn area(p:vec2<i32>,along:vec2<i32>,normal:vec2<i32>,axis:u32)->vec2<f32>{
    let limit=array<i32,3>(8,16,32)[preset];
    var a=p;
    var b=p;
    for(var k=0;k<limit;k++){
        if edge_at(a-along,1u-axis)==0. || cross_code(a,normal,axis)>0. {break;}
        a-=along;
    }
    for(var k=0;k<limit;k++){
        if edge_at(b+along,1u-axis)==0. || cross_code(b+along,normal,axis)>0. {break;}
        b+=along;
    }
    let codes=vec2<f32>(cross_code(a,normal,axis),cross_code(b+along,normal,axis));
    let d=sqrt(vec2<f32>(f32(dot(p-a,along)),f32(dot(b-p,along))));
    let uv=(16.*codes+d+0.5)/80.;
    var weights=textureSampleLevel(lookup,linear_clamp,uv,0.).rg;
    // Preserve true right-angled corners at the highest search quality.
    if preset==2u {
        let left=select(0.,1.,d.x<=d.y);
        let right=select(0.,1.,d.y<=d.x);
        let l=vec2<f32>(edge_at(a+normal,axis),edge_at(a-2*normal,axis));
        let r=vec2<f32>(edge_at(b+along+normal,axis),edge_at(b+along-2*normal,axis));
        weights*=1.-0.75*(l*left+r*right)/(left+right);
    }
    return weights;
}
@fragment fn fs_weights(i:FsOut)->@location(0) vec4<f32>{
    let p=vec2<i32>(i.clip.xy);
    let boundary=read(p).rg;
    var north=vec2<f32>(0.);
    var west=vec2<f32>(0.);
    if boundary.y>0. {north=area(p,X,Y,0u);}
    if boundary.x>0. {west=area(p,Y,X,1u);}
    return vec4<f32>(north,west);
}
fn weight(p:vec2<i32>)->vec4<f32>{
    if any(p>=vec2<i32>(textureDimensions(lookup))) {return vec4<f32>(0.);}
    return textureLoad(lookup,p,0);
}
@fragment fn fs_neighborhood(i:FsOut)->@location(0) vec4<f32>{
    let p=clamp(vec2<i32>(i.uv*vec2<f32>(textureDimensions(pixels))),vec2<i32>(0),vec2<i32>(textureDimensions(pixels))-1);
    let here=weight(p);
    let h=vec2<f32>(here.b,weight(p+X).a);
    let v=vec2<f32>(here.r,weight(p+Y).g);
    let horizontal=max(h.x,h.y)>max(v.x,v.y);
    let w=select(v,h,horizontal);
    let center=read(p);
    if w.x+w.y==0. {return center;}
    let axis=select(Y,X,horizontal);
    let lo=mix(center,read(p-axis),w.x);
    let hi=mix(center,read(p+axis),w.y);
    return (lo*w.x+hi*w.y)/(w.x+w.y);
}
