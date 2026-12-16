# Unity 2018.2.21f1 foliage and camera rendering · 2026-12-13

This supersedes the material opt-in, lens filter and SMAA entries in the
[earlier camera pass](unity-camera-render-2026-12-13.md). No title startup,
menu interaction or save data is required by these checks.

## Input and rendering contract

* The local Windows Mono player stores 1920×1080 in PlayerSettings. The
  level3 camera has PostProcessLayer 268 in mode 2, with SMAA preset 2.
  The global profile supplies a 7 m focal distance, f/19 and 129 mm lens.
  The shared renderer accepts `smaa` 0 through 2 when temporal AA is off.
  Omitting it keeps the prior behavior. The world gets edge detection,
  area weights and neighborhood blending after tone mapping. Canvas UI is
  composed later. The orthogonal 1x lookup is the 80×80 RG subtable of
  [AreaTex](https://crates.io/crates/smaa/0.21.0), with attribution beside
  the data. Three full-size temporary textures cost 10 bytes per pixel
  for an RGBA8 output, plus a 12,800-byte lookup, before alignment. They
  are released on disabling the effect. The high preset includes corner
  attenuation. No separate diagonal-pattern lookup or temporal subsamples.
* Thin-lens gather uses signed circle of confusion, a circular footprint,
  subpixel edge coverage and foreground rejection. Large footprints use
  a bounded grid. It uses one HDR intermediate. The existing authored
  two-axis near/far filter retains its two passes.
* Eligible desktop 2018.2 meshes now prefer translated material programs.
  The environment switch `CRYSIRROR_UNITY_PROGRAMS=0` selects the comparison
  path. Missing passes, cloth and atlas receivers retain PBR handling.
  A translated forward pass does not reproduce Unity's deferred pipeline.
* WindZone 112 has main strength 0.2. In the map_title bundle,
  MeshRenderer 1227 and Tree 2146 share owner 6. Tree points to
  SpeedTreeWindAsset 667. Mesh 458 has 200 vertices. On disk its first
  three TEXCOORD channels have four components each. The previous loader
  replaced Z and W with zero. The runtime now preserves up to four lanes
  in eight channels for 2018+ and keeps legacy 2017 slot ordering.
  Material 57 sets wind quality 5 and GEOM_TYPE_FROND on shader 612.
  Asset numbers are local test references only.
* The adapter samples ten-point curves, advances phases with scaled elapsed
  time and passes per-draw constants to the asset's vertex program.
  The [SpeedTree wind include](https://github.com/TwoTailsGames/Unity-Built-in-Shaders/blob/master/CGIncludes/SpeedTreeWind.cginc)
  helps identify uniform lanes. Zone pulses, spherical attenuation and
  turbulence are approximations. Asset-specific gust scheduling, response
  damping and correspondence with the original player's exact phases are
  unverified. A static shadow proxy can differ from a swaying silhouette.
* Static inspection found a single title map. The EnviroSky clock in that
  scene starts at 12:00 with ProgressTime=None. Gameplay's
  AIProject.EnvironmentSimulator updates time separately. No forced title
  night switch or change to the project clock was added.

## Reproduction

From the workspace root on macOS with Metal, using a read-only installation:

```sh
export LIBCLANG_PATH="$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib"
export UNITY_MODULES_2018="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data/Managed"
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
export CRYSIRROR_UNITY_WIND_RENDER="$PWD/target/release/crysirror"
export CRYSIRROR_UNITY_TEST_PLAYER="$CRYSIRROR_UNITY_WIND_RENDER"
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  serialized_grass_wind curve_and_spherical serialized_2017_mesh atlas_uses_secondary_uv \
  managed_camera_volumes_follow_live_overrides serialized_title_profile \
  desktop_gpu_rasterizes_static_mesh desktop_secondary_uv_selects desktop_gpu_moves_pixels \
  --include-ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p crysirror-wgpu --test gpu_smoke --test mesh_programs -- \
  smaa_preserves depth_of_field_matches_sharp part_programs_test_depth camera_volume_glow \
  directional_lightmap_uses_atlas --ignored --test-threads=1 --nocapture
```

## Observations

The five GPU tests passed on Metal. In the 96×96 high-contrast test all
three qualities changed 202 edge pixels inside the measurement region.
The focused white diagonal against a distant black plane remained
byte-identical when enabling the lens on its own. A point at 7, 8, 14,
25 and 1 m covered 1, 1, 3, 5 and 7 horizontal pixels respectively at
64×64. The 5% height cap applies at this test resolution. These checks
do not establish visual parity with the Wine screenshot, live frame time
or the image at a particular desktop window scaling factor.

The installed mesh had nonzero Z/W lanes at 200, 200 and 100 vertices
respectively across TEXCOORD0–2. The translated ForwardBase vertex variant
included GEOM_TYPE_FROND, EFFECT_BUMP, EFFECT_HUE_VARIATION and the
SpeedTree constant buffer. Under the sampled directional zone, branch
phase advanced from 1.417585 to 2.852682 between t=1 s and t=2 s.

The optional wind pixel test builds a temporary one-mesh project with
the original mesh and translated shader. It uses an isolated camera, an
identity WindZone transform, constant illumination and shader-default
textures so only vertex coverage is tested. It runs the desktop
`render` command with three sets of uniforms. The package and frames
are removed after the comparison. It does not start the game or execute
game scripts.

The release desktop build succeeded on macOS arm64. All nine selected
Unity tests passed with the final executable including the optional
384×384 silhouette check. Coverage counts were 67,460 (calm), 60,659
(1 s) and 62,370 (2 s). The respective changes in the binary coverage
masks were 7,673 and 4,763 pixels. The pose, static mesh and secondary
UV checks used synthetic triangle projects. Managed checks read the
installed PostProcessing classes and tested quality changes 0→1→2,
disabling AA and mode 3 selection. The local Unity test binary used
16 release codegen units for runtime, siglus-vm, unity, asset, scene and
wgpu. The desktop player and GPU tests used the workspace release profile.
