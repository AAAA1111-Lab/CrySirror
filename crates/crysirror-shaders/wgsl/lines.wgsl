// SPDX-License-Identifier: MPL-2.0
// World line segments (`Geometry::Lines`): unlit, one pixel wide, world-space
// positions with linear RGBA, depth-tested or drawn over everything.
struct LineFrame {
    view_proj: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> frame: LineFrame;

struct LineIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};
struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(v: LineIn) -> LineOut {
    var o: LineOut;
    o.clip = frame.view_proj * vec4<f32>(v.position, 1.0);
    o.color = v.color;
    return o;
}

@fragment
fn fs_line(i: LineOut) -> @location(0) vec4<f32> {
    return i.color;
}
