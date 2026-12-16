# Unity Mono camera targets and environment lighting · 2026-12-14

## Runtime changes

The built-in camera path sets [Camera.current for visible renderers](https://docs.unity3d.com/2018.2/Documentation/ScriptReference/MonoBehaviour.OnWillRenderObject.html).
The selected screen world view and synchronous texture targets send camera
messages. Nested cameras restore the caller's camera and active target on
return or error. A camera cannot render recursively into itself. Target
aspect, culling overrides, reset operations and both oblique matrix entry
points now use the actual view. GL.GetGPUProjectionMatrix agrees with the
reversed depth reported to managed code.

A script can supply a reflected view, clip plane, culling mask and inverted
winding. The CPU pass writes a live color target with depth and alpha test,
using the shared clipper and mip sampler. Texture updates invalidate program
bindings. The global, material and block RenderTexture setters accept color
and default subelements. Depth and stencil views are rejected explicitly.

Forward constant buffers consume scalar, vector and Matrix4x4 arrays from
the property block, material or globals. An update shorter than the first
assignment preserves the previous tail. The original vertex program is
responsible for wave displacement.

[Probe selection and blending](https://docs.unity3d.com/ru/2021.1/Manual/UsingReflectionProbes.html)
use importance, intersection and containment of probe volumes. Planar
bounds use the covered area. A point uses containment. Two local slots have
independent samplers, box uniforms and intensities. A single local probe
can blend into the environment. Renderer and terrain queries return local
components with weights. The linked manual describes the algorithm, without
establishing identical edge behavior across every supported player version.

Cubemap.Apply publishes face-major mip chains and invalidates old uploads.
DynamicGI.UpdateEnvironment samples a 16 by 16 grid on each face with
solid-angle weighting. Sky rotation, tint, exposure and ambient intensity
affect diffuse SH. Flat, gradient and custom ambient modes read the active
settings. Updates publish on the next GI step or synchronously when requested.
Scene unload and settings reset discard the scene's pending and active data.
Local light probes take priority. The shader and PBR paths share the updated
ambient data.

## Reproduction

Run from the checkout root on a system with Mono's C# compiler and a GPU.
The managed harness declares only the methods under test. Neither harness
requires installed game data.

```sh
out=$(mktemp -d)
export CAMERA_PASS_HARNESS="$out/UnityEngine.CoreModule.dll"
export CRYSIRROR_WAVE_PLAYER="$PWD/target/release/crysirror"
export CRYSIRROR_WAVE_OUTPUT="$out/waves"
mcs -target:library -out:"$CAMERA_PASS_HARNESS" crates/crysirror-unity/tests/fixtures/CameraPass.cs
cargo check --offline --locked --release -p crysirror-unity --features player --tests
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- native::render::static_world::programs:: native::bind::camera:: native::bind::graphics::offscreen:: native::bind::indirect:: property_arrays_keep_tail gpu_projection_tracks native::render::static_world::volumes:: native::render::static_world::lod:: native::bind::material::volume:: --test-threads=1
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- managed_camera_to_texture managed_environment_republishes_cubemap_and_shader_inputs animated_array_drives_vertex_displacement --ignored --test-threads=1 --nocapture
```

## Local build and test results on macOS arm64

The release desktop build, CLI help and release check including the Unity
test targets succeeded with compiler warnings. The first Cargo release
test selection passed 24 cases before the final additions. For the final
source, the Unity test harness was built directly with rustc using Cargo's
release dependency artifacts and player configuration, with optimization
disabled for the harness. It passed 33 selected ordinary tests and all
three explicitly enabled C#/GPU tests. The earlier 24 are included in this
coverage. Four tests requiring original installation files remained skipped.
The GPU test invoked the newly linked optimized release desktop binary.
The two identical inputs also produced byte-identical PNG files.

## Observations on macOS arm64

- The synthetic C# camera saw the correct current camera and the event order
  PreCull, WillRenderObject, PreRender, RenderObject, PostRender. With its layer
  excluded the triangle and WillRenderObject disappeared. Both runs restored
  the previous camera and target. The raster test independently checks
  mirrored winding, movement, transparent cutout pixels and depth rejection.
- A managed renderer filled a List of ReflectionProbeBlendInfo with two
  overlapping custom probes. C# checked the count and the identity of the
  first probe. Its returned weight was exactly 0.75 for the 3 to 1 coverage.
- A managed Cubemap changed from red to green. The old probe was unchanged
  until publication, then evaluation returned the newly published color.
  The harness also bound a global color target and confirmed that replacing
  the first of two float elements preserved the second.
- A synthetic 128 by 64 surface was drawn four times by the desktop render
  command. Changing time alone changed 861 coverage pixels. Removing the
  second component's amplitude at the same time changed 508. Repeating the
  first inputs restored the exact coverage mask. The WGSL in this harness
  exercises the packed constants and renderer. It does not test DXBC decoding.

## Spherical harmonics managed output regression

The [2017.4 instance call](https://github.com/Unity-Technologies/UnityCsReference/blob/2017.4/artifacts/generated/common/runtime/SphericalHarmonicsL2Bindings.gen.cs)
and the static calls in [2018.2](https://github.com/Unity-Technologies/UnityCsReference/blob/2018.2/Runtime/Export/SphericalHarmonicsL2.bindings.cs)
and [2019.4](https://github.com/Unity-Technologies/UnityCsReference/blob/2019.4/Runtime/Export/Math/SphericalHarmonicsL2.bindings.cs)
all use the caller's Color array. Only the harmonic struct is passed by
reference in the static call. Both bindings now evaluate the existing
shader-ready coefficients and update each result element in place.

The standalone C# harness reproduced `scalar output requires a byref`
on the previous static binding even though both arithmetic tests passed.
After the fix, both calling conventions passed the same assertions on
three directions, independent RGB terms, HDR values, alpha and a second
write observable through an alias of the original array. The Unity
profiles use synthetic managed declarations, without any game data.
The direct Rust test harness used the Cargo release dependencies as above.
With the regression included, 36 ordinary and three explicitly enabled tests
passed. The release desktop build and Unity release test check succeeded.

```sh
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- native::bind::sh::tests
# Optional rebuild of the embedded test assembly from its adjacent source
f=crates/crysirror-unity/tests/fixtures
tmp=$(mktemp -d)
mcs -target:library -out:"$tmp/UnityEngine.CoreModule.dll" "$f/SphericalHarmonics.cs"
cp "$tmp/UnityEngine.CoreModule.dll" "$f/SphericalHarmonics.dll.bytes"
```

## Boundaries

This check used the desktop 2018.2.x default. See the later
[profile and offscreen checks](unity-sky-performance-2026-12-14.md)
for the change to the 2017.4 and 2019.4 defaults.
Only a single screen world camera is selected. The synchronous CPU target
path covers static triangle meshes with unlit texture/color and cutout
semantics. Other opaque shaders report a base-color approximation. Transparent
passes, skinned geometry, post-processing, a complete replacement-shader
path and arbitrary shader execution on secondary cameras remain outside
this check. Only built-in cubemap and six-sided skies supply the sampled
background. The CPU background uses up to 512 samples per face axis. BC6H
CPU expansion clamps to 8 bits. Unsupported sky materials report a warning
and keep the previous ambient data. Realtime probe feedback, specular
prefiltering, hardware parity and performance in installed games were not
verified. No commercial game, saved game, or original installation was used.
