
@group(0) @binding(0) var depth: texture_depth_2d;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    // Bottom row first.
    let h = i32(textureDimensions(depth).y);
    let d = textureLoad(depth, vec2<i32>(i32(p.x), h - 1 - i32(p.y)), 0);
    return vec4<f32>(1.0 - d, 0.0, 0.0, 1.0);
}
