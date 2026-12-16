# Unity sky, reflection and refraction · 2026-12-14

For subsequent runtime work on camera targets, two-probe blending and sky
lighting, see the [camera and environment follow-up](unity-camera-environment-2026-12-14.md).

## Implementation

The Mono world path accepts six sky passes with one distinct face sampler
each. Face assignment follows the [Unity face conventions](https://docs.unity.com/en-us/engine/6000.3/manual/creating-environments/sky/skybox-material-reference/shader-skybox-6sided).
Each quad has inward winding and its own UVs. The sphere remains available
for other skies. The camera projection and its inverse remain invertible
when draw depth is pinned to the far plane. The pass uses the projection
of the chosen view and the project's gamma keyword.

Forward mesh shaders resolve explicit material and global textures first.
The adapter then considers a baked or custom probe intersecting the
renderer bounds, ordered by importance, smaller volume and overlap. It
publishes one probe with box projection and intensity. Disabling local
probes keeps the environment. In the active scene, [custom reflection](https://docs.unity3d.com/2018.2/Documentation/ScriptReference/RenderSettings-customReflection.html)
uses the custom cubemap, while sky mode looks for the generated reflection.
A cubemap sky's source mip chain is an approximation when no generated
chain exists. Changes of bound cube identity invalidate cached texture
bindings. The camera sky material and the scene reflection may differ.

Named GrabPass targets, the opaque color copy and the reversed depth
texture use screen texel dimensions, and their matching samplers clamp
at the screen edges. The texture content is the opaque frame. The shared
host accepts RGBA8, RGBA16Float and unsigned BC6H cubemaps in addition to
BC1/3/7. The package parser checks dimensions, complete face byte counts
and small mip tails. The importer checks the asset limit before copying.
BC6H software expansion is limited to 8-bit output.

## Scope

Original material programs remain the desktop default for Unity Mono
2018.2. Other profiles can opt in with `CRYSIRROR_UNITY_PROGRAMS=1`.
Cloth and lightmap-atlas receivers retain their separate paths. Neither
a planar reflection camera nor convolution of an arbitrary procedural sky
is supplied by this change. Two-probe interpolation, real-time probe
feedback, transparent-to-transparent GrabPass updates and extra shader
stages remain outside the verified path. No game was run for this change.

## Reproduction

```sh
cargo test --offline --locked --release -p crysirror-scene --lib -- program::cube
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- static_world::programs::sky:: static_world::programs::reflections:: render::skybox::geometry:: billboard_signature sampler_obeys_quality water_depth_and_named_grab --test-threads=1
cargo test --offline --locked --release -p crysirror-wgpu --lib -- sample_cube_faces_and_tail --ignored --nocapture
cargo test --offline --locked --release -p crysirror-wgpu --test program_environment -- --ignored --nocapture
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```

## Verification on macOS arm64

- Ten Unity tests passed. The first Cargo selection ran nine. Rerunning
  the same release test binary with the additional `water_depth_and_named_grab`
  filter exercised all ten. Coverage includes two existing particle shader
  regressions, sampler quality, both sky geometries, far depth, named screen
  inputs, projection parameters, reflection settings, probe bounds, priority,
  usage, gain and box uniforms.
- Two cube package tests passed. The program module was built as a
  standalone `rustc --test` harness against Cargo release dependencies.
  The Cargo command above runs those tests from the full scene crate.
- One offscreen GPU readback test passed. It checked +X, −X, +Y, −Y,
  +Z and −Z at three mip levels with BC1, its software fallback, RGBA8
  and RGBA16Float. Values from 2 through 19 survived the floating-point
  path. BC6H byte counts were tested, its pixel values were not.
- The 64×64 program test uses independent WGSL passes and generated data.
  The upper left and upper right pixels were [0,0,255] and [255,0,0].
  The lower pass reads the opposite side of the opaque background and
  adds one eighth of the second mip's green radiance of 4. The two
  resulting sRGB values were [188,188,0] and [0,188,188]. This checks
  simultaneous scene-color and HDR cube sampling in the shared renderer.
  It does not compare the source material's visual appearance or waves.

Regenerating the public reference with the existing release generator
left the three files byte-identical and retained fingerprint
`bf4dde054085641e`. The internal GLB cube format acquired new variants.
Exhaustive Rust matches on `program::cube::Compression` need arms for
`Rgba8`, `Rgba16Float` and `Bc6hUnsigned`. Older packages are unchanged.

## Compilation

The locked, offline desktop release build completed on macOS arm64
with warnings. The rebuilt `target/release/crysirror --help` exited
successfully. No window or commercial game was started.
