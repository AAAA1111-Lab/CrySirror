// SPDX-License-Identifier: MPL-2.0
// The stock UC1 post motion FP and its source-depth inspection pass
// read the high, middle, and low D24 bytes in the A, R, and G lanes
// respectively. This is not the ocean pass's linear metric-W texture.
@group(0) @binding(0) var scene_depth: texture_depth_2d;

@vertex fn vs_main(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4f {
    let x=f32((vertex<<1u)&2u);
    let y=f32(vertex&2u);
    return vec4f(2.*x-1.,2.*y-1.,0.,1.);
}

@fragment fn fs_main(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let z=textureLoad(scene_depth,vec2i(at.xy),0);
    // The adapter's D32F source has normalized non-reversed depth.
    // Quantize it once to the stock shader's integer input domain.
    let depth24=min(u32(round(clamp(z,0.,1.)*16777215.)),0xffffffu);
    return vec4f(f32((depth24>>8u)&255u),f32(depth24&255u),0.,f32(depth24>>16u))/255.;
}
