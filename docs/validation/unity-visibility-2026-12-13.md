# Unity 2018.2.21f1 visibility, lighting and focus · 2026-12-13

This revises the [previous focus measurements](unity-wind-smaa-2026-12-13.md).
The tests use serialized player data read-only and a separate offscreen
render harness. The harness submits its own scene without starting the game.

## Rendering changes

* The static world selects [LODGroup](https://docs.unity3d.com/2018.2/Documentation/Manual/class-LODGroup.html)
  meshes before preparing geometry, materials and shadow casters. The selection
  uses the active camera, transformed reference point, group size, largest
  scale, quality bias, minimum level and ForceLOD. Below the final threshold
  the group disappears. Groups with a billboard-only interval keep the last
  mesh during that interval. Billboard rendering and fade blending remain open.
  Static bounds outside the camera skip color draws and retain shadow casters.
* For linear projects the setting
  [lightsUseLinearIntensity](https://docs.unity3d.com/2018.2/Documentation/ScriptReference/Rendering.GraphicsSettings-lightsUseLinearIntensity.html)
  determines whether intensity is applied before or after conversion.
  ForwardBase packs four [vertex lights](https://docs.unity3d.com/2018.2/Documentation/Manual/SL-UnityShaderVariables.html)
  into the translated program when the variant accepts them. Selection uses
  layer masks, world-space bounds, range and estimated contribution. This
  does not implement per-pixel ForwardAdd, local shadows or Unity's exact light ranking.
* Anisotropy respects the texture opt-out and quality setting following
  [Texture.anisoLevel](https://docs.unity3d.com/jp/current/ScriptReference/Texture-anisoLevel.html).
  A sampler requesting anisotropy uses linear mip filtering as required by wgpu.
  Point textures retain nearest sampling.
* Far defocus uses the 2–4 pixel blend of the
  [PPv2 final composite](https://github.com/Unity-Technologies/PostProcessing/blob/v2/PostProcessing/Shaders/Builtins/DepthOfField.hlsl).
  The shader bypasses the disk gather when the far contribution is zero.
  Foreground filtering remains a local gather. The entire multi-pass PPv2
  bokeh and foreground scatter pipeline has not been reproduced.
* Program updates serialize their uniform words directly. The renderer
  skips identical uniform buffers and reuses bind groups while the underlying
  depth, color and shadow texture views remain unchanged.

## Reproduction

Run from the workspace root on macOS with the local player data installed.

```sh
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
export UNITY_MODULES_2018="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data/Managed"
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
export CRYSIRROR_UNITY_WIND_RENDER="$PWD/target/release/crysirror"
export CRYSIRROR_UNITY_TEST_PLAYER="$CRYSIRROR_UNITY_WIND_RENDER"
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  static_world::lod:: sampler_obeys animated_world_batch vertex_light_mask world_sun_uses \
  serialized_grass_wind curve_and_spherical serialized_2017_mesh atlas_uses_secondary_uv \
  managed_camera_volumes_follow_live_overrides serialized_title_profile \
  desktop_gpu_rasterizes_static_mesh desktop_secondary_uv_selects desktop_gpu_moves_pixels \
  --include-ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p crysirror-wgpu --test gpu_smoke --test mesh_programs -- \
  smaa_preserves depth_of_field_matches_sharp part_programs_test_depth camera_volume_glow \
  directional_lightmap_uses_atlas --ignored --test-threads=1 --nocapture
```

## Observations on Apple M4 Max, Metal

- The serialized level3 camera at (2.62, 14.73, 120) has vertical FOV 40 degrees.
  Quality settings give LOD bias 2 and anisotropic filtering mode 2.
  Linear light intensity is disabled. Camera-relative selection in the static
  map harness kept 115 of 267 unique mesh members across 118 groups.
  This counts mesh references before live activation, frustum and shadow decisions.
- The map contains four point lights. The isolated test uses a controlled red
  source to measure the actual SpeedTree vertex variant, with the test texture
  left white and ambient set to 0.1 to leave headroom. Full white ambient
  clipped the comparison in the first trial.
- Five offscreen GPU tests passed. In the 64×64 focus harness the 14 m and
  25 m points kept a one-pixel footprint, previously three and five respectively.
  The 70 m point covered seven pixels including fractional edges and retained
  0.807 linear intensity in the center. The near 1 m point still covered seven
  pixels. The tests also covered SMAA, fog and glow, directional lightmaps and
  depth ordering.
- The release desktop build succeeded with warnings. All 16 selected Unity
  tests passed using the rebuilt desktop renderer for the offscreen checks.
  With an identical wind sample and camera, 51,637 pixels became brighter
  in red and retained green and blue, with unchanged silhouette. Changing
  only wind changed 7,673 and 4,763 silhouette pixels in successive comparisons.
- The CPU serialization harness measured 150 updates with 512 uniform words
  each and one interleaved despawn, with equal decoded commands and a valid
  ServiceBatch. The median of 15 release samples was 1.153 ms for the previous
  JSON construction and 0.310 ms for the direct path. This excludes script
  execution, host parsing, GPU execution and presentation. No live title,
  Wine comparison, end-to-end frame time or windowed stutter was measured.
