# Unity 2018.2.21f1 camera and canvas rendering · 2026-12-13

## Scope

The Wine reference shows the menu after input. Earlier local CrySirror captures
were taken at the prompt. They have different UI states and resolutions.
This pass uses serialized data, engine assemblies and synthetic GPU scenes.
No retail game was launched. There is no post-change same-frame comparison.

### Camera input

In the local 2018.2.21f1 installation, level3 object 268 is an enabled
PostProcessLayer. Object 292 is a global PostProcessVolume of weight 1.
Its shared profile is object 243 in sharedassets3.assets. The layer mask
0x100 selects layer 8 on volume owner 69. MainCamera object 41 has camera
91 (rendering path 3), four LuxWater components, and a disabled
AmplifyOcclusionEffect. EnviroSky is on object 13. Read-only inspection
found the following serialized settings. A request in an asset does not
establish that its shader ran in the original player.

| Effect | Authored values | CrySirror path |
| --- | --- | --- |
| Bloom | intensity 0.3, threshold 0.66, knee 0.8, clamp 1 | sRGB threshold conversion, soft knee, tinted additive glow |
| Ambient occlusion | intensity 0.2 | shared screen-space AO |
| Depth of field | focus 7, aperture 19, focal length 129 mm, kernel 1 | thin-lens coefficient mapped to near/far ramps and a separable kernel |
| Color grading | LDR, Lut_Default, contribution 1 | texture 36, RGB24, 1024 × 32, blue slices with interpolated display RGB |
| Vignette | classic, center (0.5, 0.6), intensity 0.35, smoothness 0.15 | scene-only parametric attenuation |
| Screen-space reflections | preset 5 overrides the serialized 16 steps and thickness 8 with 48 and 16 | deferred-camera gate with the shared reflection marcher, resolution and history differ |
| Auto exposure | inactive | stays off |
| Anti-aliasing | mode 2 | SMAA unresolved. Only temporal mode selects the shared TAA path |

The adapter reads live managed overrides and resolves layer masks, trigger
distance, priority, weight, internal vs shared profiles and active settings.
Shared scene and wgpu services own fog, irradiance, post effects and distance
field glyph sampling. The canvas is composed after the world view. Projected
glyph materials opt in through distance-field metadata. Bitmap fonts retain
the image path.

### Limits

The physical depth of field, bloom pyramid, AO algorithm and color curves
are not a complete reproduction of Unity's Post Processing Stack. Only
classic vignettes and LDR strip LUTs are covered. Atlas import uses the
secondary UV set and free texture slots, without support for all conflicting
maps, shadow masks or HDR lightmap encodings. Per-renderer probes in the
translated mesh path still require `CRYSIRROR_UNITY_PROGRAMS`. The default
path receives scene ambient harmonics. No new cloud, water, particle
distortion, font shaping or multiple world-camera implementation was
verified in this pass.

## Reproduction

Run from the workspace root on a Mac with a Metal device. Set
`UNITY_MODULES_2018` to the original title's `AI-Syoujyo_Data/Managed`.
The serialized test opens the installation through DiskVfs and only
loads CoreModule, PhysicsModule and the post-processing package into
an empty engine. The desktop tests generate small original triangle
meshes in a temporary directory and call the desktop `render` command.
The test filters below intentionally exclude player startup tests.

```sh
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
export UNITY_MODULES_2018="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data/Managed"
export CRYSIRROR_UNITY_TEST_PLAYER="$PWD/target/release/crysirror"
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  render::static_world::volumes:: desktop_secondary_uv_selects desktop_gpu_rasterizes_static_mesh \
  atlas_uses_secondary_uv camera_probe_preserves world_sun_uses_project_color serialized_mesh_uses \
  light_probes::tests:: normal_and_gloss_conversion --include-ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p crysirror-wgpu --test gpu_smoke --test mesh_programs -- \
  distance_glyph_reconstructs part_programs_test_depth camera_volume_glow \
  gaussian_view_depth_fog_is_constant directional_lightmap_uses_atlas --ignored --test-threads=1 --nocapture
```

The local test builds used 16 codegen units for runtime, siglus-vm, unity,
asset, scene and wgpu via per-package Cargo configuration. The regular
desktop build uses the workspace release profile. To inspect future runtime
values, set `CRYSIRROR_UNITY_DRAW_REPORT` to a writable diagnostics path and
look for `WorldCamera` alongside the sky bindings and canvas draw list.

## Results

All five requested Metal offscreen tests passed. With flat gray input,
linear fog yielded RGB (187, 187, 187), exponential fog (218, 218, 218).
Vignette left the center unchanged and lowered the edge to (89, 89, 89).
The high glow threshold preserved the input. The low threshold gave
(255, 187, 187). The synthetic strip produced (187, 68, 0) at full weight
and (187, 128, 94) at half weight. Reset restored the input. The glyph
test separated black exterior, green face and red border. The other tests
covered depth state, directional lightmap response and uniform fog depth.

The desktop release linked successfully. All 15 selected Unity tests passed
(287 filtered out). Two invoked the newly built desktop binary with synthetic
meshes. The UV0 red / UV1 green receiver returned RGB (37, 227, 47) at the
center and kept the blue clear outside the triangle. The installed-data test
decoded the deferred camera and restored the profile through the adapter,
including reflection distance 590, 48 steps and thickness 16. Decoded LUT
RGB was (0, 250, 0) at top left and (116, 115, 119) at (528, 15). The live
parameter test used package types with constructed components and verified
priority, blend, overrides and layer masking. No test here rates retail
menu appearance, frame rate or controller interaction.

The generated API fingerprint is `7a3b196de7c952f0`. Local outputs are in
`target/unity-validation/render-2018-20261213/` and contain no game images.
