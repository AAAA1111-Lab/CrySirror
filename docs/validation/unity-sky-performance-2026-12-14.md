# Unity Mono title rendering and memory, 2026-12-14

## Scope

The measured route uses the installed AI-Syoujyo 1.1.2 player data,
Unity 2018.2.21f1, on an Apple M4 Max with Metal. The original Windows
player path selects the project. CrySirror executes its Mono assemblies.
Each process has a new QA directory. The route ends at the new-game
confirmation. No existing save is required. The Wine image supplied by
the owner is a visual reference at a different resolution.

## Reproduction

Run from the main repository directory. Use the same command with the
before and after release executables. The input track records canvas
coordinates at 1920 × 1080. It includes a short Game Start click and a
second, longer click. Neither answers the confirmation prompt.

```sh
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
r=$(mktemp -d)
export CRYSIRROR_OFFSCREEN_TIMING_RANGE=990:1089
export CRYSIRROR_HEADLESS_CAPTURE_AT=1100,1260,1400,1550
export CRYSIRROR_CLR_HEAP_REPORT="$r/heap.txt"
export CRYSIRROR_UNITY_DRAW_REPORT="$r/draw.txt"
/usr/bin/time -l ./target/release/crysirror play \
  "$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo.exe" \
  --headless --no-audio --data-dir "$r/qa" --frames 1750 \
  --input-track docs/validation/fixtures/ai-title-slots.json \
  --capture "$r/screen.png" >"$r/run.json" 2>"$r/play.log"
```

The timing range forces one full offscreen draw per tick. Tick 990 is
the first GPU submission, after simulation has loaded the scene. Ticks
1010 through 1089 are the 80 warm samples. Report the median, nearest
rank P95 and maximum of `tick_and_submit_ms`. Capture and PNG readback
are outside this range. Separate GPU timestamp samples are asynchronous
and incomplete. CPU submission, GPU time, physical footprint and RSS
must not be added together. The other ticks use sparse presentation.
These measurements cannot establish windowed FPS or a long-term leak.

## Implementation evidence

- Four draws named Water_Plane and its three numbered copies referred to
  the same missing generated texture. The host names a resource by its
  upload slot and content hash. A pixel revision can change while the
  URI stays identical. Releasing the old URI then removed the new upload
  from the same tick. The adapter now retires only a distinct old URI.
  Pending uploads and live bindings survive collection. Retiring unused
  images also invalidates cached draws referencing those images.
- Static Texture2D program inputs use decoded staging pixels, preserving
  serialized dimensions for texel-size uniforms. Mutable pixels remain
  authoritative. Shadow-only companions keep cutout coverage without
  loading unused lighting maps. GPU texture views are retired after the
  last consuming instance changes. Row reversal works in place.
- CPU samples of the old executable included weather coverage, shadow
  cookie filtering and PNG encoding. Row bands parallelize independent
  cookie samples with the same channel order and rounding. Dynamic
  targets use a faster lossless PNG encoder.
- Shader properties now use [ShaderLab color declarations](https://docs.unity3d.com/es/2018.3/Manual/SL-PropertiesInPrograms.html).
  [Global colors](https://docs.unity3d.com/ru/2019.3/ScriptReference/Shader.SetGlobalColor.html)
  are vectors. The old name heuristic converted values such as
  `_scatteringColor` a second time. The installed EnviroSky.SetupShader
  calls SetGlobalColor at IL_061c and IL_0641.
- Unity 2017.4, 2018.2 and 2019.4 desktop forward programs share the
  renderer. Shader metadata is shared, with D3D11 blobs released after
  frame assembly. Synthetic tests exercise split keyword tables and
  segment-relative offsets. The [segment table reference](https://github.com/Perfare/AssetStudio/blob/master/AssetStudioUtility/ShaderConverter.cs#L868-L913)
  supplements the serialized layouts. No installed 2017.4 or 2019.4
  project was run here. Untranslatable materials still use the existing
  fallback.
- A type-tree reader subtracted two from the subtree span even for a
  leaf. Overflow checks exposed this in the installed LOD, vegetation
  and volume tests. The corrected code looks only inside that subtree
  and distinguishes a sole array child from a record with more fields.

## Independent camera benchmark

A synthetic 640 × 360 secondary camera rendered 61 frames of a cubemap.
The direction test follows the [built-in sky rotation](https://github.com/TwoTailsGames/Unity-Built-in-Shaders/blob/master/DefaultResourcesExtra/Skybox-Cubed.shader#L29-L55).
The cache is keyed by source identity, dimensions and revisions. Tint,
exposure and orientation stay live. Three alternating optimized harness
runs gave median run P95 of 7.233 ms before and 3.437 ms after, excluding
the first frame. Median peak process footprint changed from 45,302,288
to 9,880,080 bytes. The main title uses a different procedural sky path.

## Harness checks

The local Unity test executable used rustc with edition 2024, player and
managed-runtime features, the existing release dependencies and overflow
checks. The filters below also work with a Cargo test harness. In total
49 focused checks passed. All eight tests skipped on the first invocation
were then explicitly run and passed, including the original LOD,
SpeedTree and camera-volume checks. The LOD harness found 118 groups,
267 members and 115 selected renderers at the authored camera. Separate
installed-data tests for sky passes and cube bindings, the weather
shader and the moon sphere passed. Two GPU tests passed on Metal.

```sh
out=$(mktemp -d)
export UNITY_AI_DATA="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data"
export UNITY_MODULES_2018="$UNITY_AI_DATA/Managed"
export UNITY_QA_STATE="$out/state"
mkdir -p "$UNITY_QA_STATE"
export CAMERA_PASS_HARNESS="$out/UnityEngine.CoreModule.dll"
mcs -target:library -out:"$CAMERA_PASS_HARNESS" crates/crysirror-unity/tests/fixtures/CameraPass.cs
export CRYSIRROR_WAVE_PLAYER="$PWD/target/release/crysirror"
export CRYSIRROR_WAVE_OUTPUT="$out/waves"
run_unity_render_checks() {
  cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
    native::bind::sh:: native::render::static_world::programs:: native::bind::camera:: \
    native::bind::graphics::offscreen:: native::bind::indirect:: property_arrays_keep_tail \
    gpu_projection_tracks native::render::static_world::volumes:: native::render::static_world::lod:: \
    native::bind::material::volume:: shader::tests:: retiring_textures native::bind::graphics::weather:: \
    shadow_proxy harvest_leaf --test-threads=1 "$@"
}
run_unity_render_checks
run_unity_render_checks --ignored
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
  installed_ai_sky_camera_resolves_both_original_passes_and_cube_bindings \
  installed_ai_shader_find_resolves_the_original_weather_program \
  installed_ai_moon_shader_renders_the_original_textured_sphere --ignored --test-threads=1
cargo test --offline --locked --release -p crysirror-wgpu --lib -- \
  program::tests::retire_replaced_program_images \
  program::tests::blend_shapes_then_skinning_deform_the_drawn_positions --ignored --test-threads=1
```

## Remaining image-effect gap

The two submitted sky passes have real sphere geometry and the star and
galaxy cube bindings. The installed Assembly-CSharp method
`EnviroSkyRendering.OnRenderImage` separately calls
`CreateCloudsRenderTextures` at IL_0113 and `RenderClouds` at IL_013a.
The material setup at IL_01a0 and blits at IL_01ad and IL_01be use
previous-frame data. `EnviroLightShafts.OnRenderImage` also uses
multiple blits. These are conditional paths in the original IL.
The current camera callbacks do not execute that full image-effect
chain. Neither a weather map nor a successful background draw establishes
volumetric clouds or matching fog, shafts and exposure.

## Installed results

Both optimized desktop builds exited 0 at frame 1750. Each reported
`window_created=false` and `audio_emitted=false`. Frame 1100 showed
Press Any Button. At 1400 Game Start was selected, at 1550 the three
empty slots were visible, and at 1750 the first slot had opened the
confirmation. The short Game Start input alone did not establish entry.
The longer click opened the panel on this track. The confirmation was
already reachable on the baseline. No Yes selection, saved-world load
or gameplay was tested.

| Metric | Before | After |
|---|---:|---:|
| Process wall time, sparse 1750 ticks | 85.57 s | 65.10 s |
| First offscreen submit | 11.466 s | 4.835 s |
| Warm tick + submit median | 47.84 ms | 39.05 ms |
| Warm P95 | 49.97 ms | 41.30 ms |
| Warm maximum | 52.83 ms | 43.01 ms |
| Worst tick after first submit, ticks 991–1089 | 174.67 ms | 96.24 ms |
| Warm tick excluding submit, median | 32.33 ms | 24.08 ms |
| Warm CPU submit median | 15.47 ms | 15.01 ms |
| Peak physical footprint | 10.183 GiB | 7.836 GiB |
| Maximum RSS | 6.715 GiB | 4.912 GiB |
| Pre-draw physical footprint, frame marker 800 | 3.552 GiB | 2.487 GiB |
| Title menu, marker 1200 | 7.019 GiB | 5.142 GiB |
| Slot screen, marker 1500 | 7.096 GiB | 5.477 GiB |
| Confirmation interval, marker 1700 | 6.546 GiB | 4.651 GiB |
| Final program draws / errors | 343 / 4 | 347 / 0 |

Physical samples use macOS proc_pid_rusage at approximately 250 ms
intervals, grouped by last reported heap marker (100-tick resolution).
Peaks come from /usr/bin/time -l. There was other compilation on the Mac
during these measurements. One pair of runs estimates the change under
these conditions. Neither shader cache state nor file cache coldness was
controlled. Only 11 GPU timestamps survived per warm interval. No GPU
speedup is inferred. Input, resolution and scene density were unchanged.

At marker 1700 both processes had 6509 Unity objects. Live managed
payload was 315,250,528 versus 315,248,704 bytes. Retained texture RGBA
fell from 966,777,124 to 159,111,460 bytes. The model PNG cache fell from
313,937,852 to 23,011,314 bytes. These counters cover distinct parts of
the engine and do not account for every resident page or Metal resource.

At frame 1400 the water surface was visible through the gate. At frame
1260 the top sky rectangle (820,30)–(1090,82) changed from mean sRGB
(0,33,117) to (15,81,165), and the water region (923,584)–(995,616)
changed from (17,82,170) to (152,250,250). Cloud cover remains missing
and atmospheric lighting still differs from Wine. Particle material
execution, distortion and EmitParams warnings persist. The initial stall
and the warm P95 both remain too high for 60 Hz.

Local evidence is under the ignored directory
`target/unity-validation/ai-title-20261214/`. The folders
`before-release` and `after-release` hold the original PNGs, timing
JSON, process CSV, reports and logs. No game files are included in Git.
