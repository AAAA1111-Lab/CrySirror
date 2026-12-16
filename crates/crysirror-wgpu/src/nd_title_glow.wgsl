// SPDX-License-Identifier: MPL-2.0
// Verified narrow title integration: extract the incremental RGB halo using
// identical half-scene baseline. The host's alpha is not native transmittance
// or native view depth and does not participate in this branch.
struct TitleGlowBank {
    threshold_weights: vec4<f32>,
    scale_bias_power: vec4<f32>,
    reduce_gain: vec4<f32>,
}
@group(0) @binding(0) var<uniform> title: TitleGlowBank;
@group(0) @binding(1) var hdr_in: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> seed: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> half_scene: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> blurred: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read_write> delta_out: array<vec4<f32>>;
@group(0) @binding(6) var<storage, read> delta_in: array<vec4<f32>>;

const full_dims = vec2<u32>(1280,720);
const half_dims = vec2<u32>(640,360);
const low_dims = vec2<u32>(160,90);
const floor_half = vec4<u32>(0x068du);

fn pack_words(x:vec4<u32>) -> vec2<u32> {
    return vec2<u32>(x.x|(x.y<<16u), x.z|(x.w<<16u));
}

fn unpack_words(v:vec2<u32>) -> vec4<u32> {
    return vec4<u32>(v.x&65535u,v.x>>16u,v.y&65535u,v.y>>16u);
}

fn exact_positive_half(x: f32) -> u32 {
    // The source attachment is already exactly float16. Do not require the
    // float16 ALU or pack built-in capability merely to recover its bits.
    if x<0.00006103515625 {return u32(x*16777216.);}
    return (bitcast<u32>(x)-0x38000000u)>>13u;
}
fn read_hdr(p:vec2<u32>) -> vec4<u32> {
    let c=textureLoad(hdr_in, vec2<i32>(p), 0).rgb;
    // Outside the established unsigned retail HDR domain, reject the lane
    // for this opt-in contribution instead of injecting a non-finite halo.
    let valid = (c>=vec3<f32>(0.)) & (c<=vec3<f32>(65504.));
    let q=select(vec3<f32>(0.),c,valid);
    return vec4<u32>(exact_positive_half(q.x),exact_positive_half(q.y),exact_positive_half(q.z),0u);
}

@compute @workgroup_size(8,8)
fn cs_seed(@builtin(global_invocation_id) i:vec3<u32>) {
    if any(i.xy>=low_dims){return;}
    var area:array<vec4<f32>,16>;
    for(var k=0u;k<16u;k+=1u){
        let p=i.xy*4u+vec2<u32>(k%4u,k/4u);
        let xy=2u*p;
        let out=nd_brightpass(read_hdr(xy),read_hdr(xy+vec2<u32>(1u,0u)),
              read_hdr(xy+vec2<u32>(0u,1u)),read_hdr(xy+vec2<u32>(1u)),title.threshold_weights,title.scale_bias_power);
        half_scene[p.y*half_dims.x+p.x]=pack_words(out.scene_half);
        area[k]=out.bright;
    }
    seed[i.y*low_dims.x+i.x]=pack_words(nd_glow_reduce(area));
}

fn low_at(q: vec2<i32>) -> vec4<u32> {
    let p=vec2<u32>(clamp(q,vec2<i32>(0),vec2<i32>(low_dims)-vec2<i32>(1)));
    return unpack_words(blurred[p.y*low_dims.x+p.x]);
}

@compute @workgroup_size(8,8)
fn cs_delta(@builtin(global_invocation_id) i:vec3<u32>) {
    if any(i.xy>=half_dims){return;}
    let p=vec2<i32>(floor((vec2<f32>(i.xy)+0.5)*0.25-0.5));
    let taps=array<vec4<u32>,4>(low_at(p),low_at(p+vec2<i32>(1,0)),low_at(p+vec2<i32>(0,1)),low_at(p+vec2<i32>(1)));
    let owner=i.y*half_dims.x+i.x;
    let base=unpack_words(half_scene[owner]);
    let effected=nd_spu_unpack(nd_bloom_upsample(i.xy,taps,base,title.reduce_gain.x)).rgb;
    let reference=nd_spu_unpack(nd_bloom_upsample(i.xy,array<vec4<u32>,4>(floor_half,floor_half,floor_half,floor_half),base,title.reduce_gain.x)).rgb;
    delta_out[owner]=vec4<f32>(effected-reference,0.);
}

fn half_at(q:vec2<i32>) -> vec3<f32> {
    let p=vec2<u32>(clamp(q,vec2<i32>(0),vec2<i32>(half_dims)-vec2<i32>(1)));
    return delta_in[p.y*half_dims.x+p.x].rgb;
}

@vertex
fn vs_composite(@builtin(vertex_index) id:u32) -> @builtin(position) vec4<f32> {
    let p=vec2<f32>(f32((id<<1u)&2u),f32(id&2u));
    return vec4<f32>(p*2.-1.,0.,1.);
}

@fragment
fn fs_composite(@builtin(position) xy:vec4<f32>) -> @location(0) vec4<f32> {
    let p=vec2<i32>(xy.xy);
    let q=(vec2<f32>(p)+0.5)*0.5-0.5;
    let lo=vec2<i32>(floor(q));
    let t=fract(q);
    let left=half_at(lo)*(1.-t.y)+half_at(lo+vec2<i32>(0,1))*t.y;
    let right=half_at(lo+vec2<i32>(1,0))*(1.-t.y)+half_at(lo+vec2<i32>(1))*t.y;
    let src=textureLoad(hdr_in,p,0);
    return vec4<f32>(src.rgb+left*(1.-t.x)+right*t.x,src.a);
}
