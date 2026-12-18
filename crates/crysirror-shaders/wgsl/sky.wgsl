// SPDX-License-Identifier: MPL-2.0
// Environment background, drawn at the far plane after opaque geometry.
struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};
@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> SkyOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - vec2<f32>(1.0);
    var o: SkyOut;
    o.clip = vec4<f32>(p, 1.0, 1.0);
    o.ndc = p;
    return o;
}
@fragment
fn fs_main(i: SkyOut) -> @location(0) vec4<f32> {
    // inv_view_proj is unjittered: the sky does not shimmer under TAA.
    let far = frame.inv_view_proj * vec4<f32>(i.ndc, 1.0, 1.0);
    let dir = far.xyz / far.w - frame.camera_pos.xyz;
    let c = textureSampleLevel(env_source, env_sampler, equirect_uv(dir), 0.0).rgb;
    // Fog toward the far plane (capped by max opacity, like UE's sky fog).
    if frame.reduced_fog.y>0.5 && frame.misc.w==0. && frame.planar_mode.y<0.5 {
        // The screen resolve already owns the far depth branch. Do not first
        // paint the background with a second generic Gaussian atmosphere.
        return vec4<f32>(c*frame.env.x,1.);
    }
    // Without a reduced-particle resolve the far branch can be evaluated
    // directly here. Opaque pixels are depth-tested out. Keep atmospheric
    // scatter out of the source map used for irradiance and specular IBL.
    let remote = frame.post_fog_bank[5];
    if remote.w > 0. && frame.misc.w == 0. && frame.planar_mode.y < 0.5 {
        let range = frame.post_fog_bank[4];
        let forward = max(-(frame.view * vec4<f32>(dir,0.)).z, 1e-6);
        let altitude = frame.camera_pos.y + 1000. * dir.y / forward;
        let v = clamp(altitude * range.z + range.w, 0., 1.);
        let d = max(1000. * range.x + range.y, 0.);
        // Normalize the reciprocal response at both endpoints. Subtracting
        // two rounded half constants makes a visible jump as v reaches zero.
        let k = 0.6181640625;
        let angular = (1. + k) * v / (k + v);
        let opacity = clamp(remote.w * (1. - exp2(-d*d)) * angular, 0., 1.);
        // Single-pass approximation outside the full HDR resolve. Match
        // the haze to the local sky luminance so a bright scatter bank
        // cannot become a second light source in the exposure meter.
        let sky = c * frame.env.x;
        let luma = vec3<f32>(0.2126, 0.7152, 0.0722);
        let gain = min(1., dot(sky, luma) / max(dot(remote.rgb, luma), 1e-6));
        return vec4<f32>(mix(sky, remote.rgb * gain, opacity), 1.);
    }
    let fog = evaluated_height_fog(frame.camera_pos.xyz + normalize(dir) * frame.clusters.y);
    // Irradiance captures read alpha as hit distance; 0 marks a miss.
    return vec4<f32>(mix(c * frame.env.x, fog.rgb, fog.a), select(1.0, 0.0, frame.misc.w > 0.5));
}
