// SPDX-License-Identifier: MPL-2.0
// Transfer CrySirror's actual current opaque color and prepass depth to
// the interfaces consumed by the BCUS98103 ocean material. There is no
// approximation via absent depth, fake reflection or constant tail.
struct Frame { clip: vec4<f32>, far: vec4<f32> };
@group(0) @binding(0) var primary: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> frame: Frame;

@vertex fn vs_main(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vertex << 1u) & 2u);
    let y = f32(vertex & 2u);
    return vec4<f32>(x * 2. - 1., y * 2. - 1., 0., 1.);
}

fn primary_logluv(rgb: vec3<f32>) -> vec4<f32> {
    // Inverse of the three literal DP3 rows in the original water FP.
    let mr = vec3<f32>(3.103515625,-0.86181640625,-0.4140625);
    let mg = vec3<f32>(-1.06640625,1.93359375,0.04400634765625);
    let mb = vec3<f32>(-1.1015625,-1.38671875,1.1630859375);
    let a = cross(mg,mb);
    let b = cross(mb,mr);
    let c = cross(mr,mg);
    let q = (a * rgb.r + b * rgb.g + c * rgb.b)/dot(mr,a);
    if q.y <= 0. {
        return vec4<f32>(0.);
    }
    let d = q.z - 0.66650390625*q.x + 4.*q.y;
    if d <= 0. {
        return vec4<f32>(0.);
    }
    let xy = (q.xy * (12./d) - 0.0012197494506835938)
        / vec2<f32>(5.59765625,2.48828125);
    let ex = clamp(log2(q.y)+64., 0., 255.999);
    return vec4<f32>(clamp(xy,vec2<f32>(0.),vec2<f32>(1.)),fract(ex),floor(ex)/255.);
}

struct Targets {
    @location(0) color: vec4<f32>,
    @location(1) depth: vec4<f32>,
};

@fragment fn fs_main(@builtin(position) at: vec4<f32>) -> Targets {
    let xy = vec2<i32>(at.xy);
    let z = textureLoad(depth,xy,0);
    let m = frame.clip;
    // O11.w == O0.w in the native VP. The FP subtracts it from
    // primary depth alpha. Reconstruct that same perspective W from Z/W.
    let den = z*m.z-m.x;
    var eye_w = frame.far.x;
    if z < 1. && abs(den) > 1e-12 {
        let vz = (m.y-z*m.w)/den;
        eye_w = clamp(vz*m.z+m.w, 0.,frame.far.x);
    }
    return Targets(primary_logluv(max(textureLoad(primary,xy,0).rgb,vec3<f32>(0.))),
        vec4<f32>(0.,0.,0.,eye_w));
}
