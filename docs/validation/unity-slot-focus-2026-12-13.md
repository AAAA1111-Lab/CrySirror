# Unity 2018.2.21f1 · dynamic UI rows and camera focus

## Title slot analysis

The symptom was a visible save row with no confirmation dialog after a click.
The local Assembly-CSharp metadata and IL establish this control flow.

* `AIProject.TitleLoadScene.StartLoad` detaches the previous children,
  instantiates a row, calls `Transform.SetParent(parent, false)` (IL_027e)
  and subscribes to the row's `btnEntry` click (IL_03fa).
* The per-row closure checks WorldList for the zero-based slot number,
  chooses the confirmation text, sets Yes/No actions and calls
  `Manager.Game.LoadDialog` (IL_00c6). The dialog is instantiated from the
  common scene bundle. The Yes handler branches between a saved world
  and new-world setup. Auto-save is a separate button.
* In the same player's UnityEngine.UI assembly, Graphic removes its entry
  before a parent change. OnTransformParentChanged caches the new canvas
  and registers the graphic again. Descendant graphics rely on
  OnCanvasHierarchyChanged. LayoutGroup marks layout dirty when it receives
  OnTransformChildrenChanged. GraphicRaycaster reads the managed registry.
  An object can have a drawn CanvasRenderer without being in that registry.

Script-visible parent changes now dispatch those notifications outside the
world lock and refresh script enable state when the hierarchy becomes
active or inactive. The raw world operation still serves deserialization.
No scene shortcut, slot-selection override or save-file modification is used.

## Focus

The earlier [camera validation](unity-camera-render-2026-12-13.md) used
linear ramps for lens blur. That approximation could smear an in-focus
detail too early. The adapter now translates the installed post-processing
package's focal length, aperture, focus and kernel size into a thin lens.
In DepthOfFieldRenderer.Render (IL_000e–008c), the film height scales with
the target height. Converting the radius to pixels cancels that factor.
For focal length f in metres, focus F, aperture N and positive view depth z,
the radius is `f² × 1080 / (2 × 0.024 × N × (F − f)) × |1 − F/z|`.
CalculateMaxCoCRadius caps the result at the smaller of `6 + 4 × kernel`
and 5% of the screen height. The shared renderer uses a separable
approximation of the disk footprint. The original package's complete
bokeh and temporal passes have not been replicated.

## Reproduction

Only the engine modules, Mono framework, a synthetic C# harness and
read-only profile inspection are required. No game loop or user save is
part of the tests.

```sh
export UNITY_MODULES_2018="$HOME/Downloads/game-illusion-AI-Syoujyo/AI-Syoujyo_Data/Managed"
m="$UNITY_MODULES_2018"
export UNITY_CANVAS_HARNESS="$(mktemp -d)/CanvasReparent.dll"
mcs -target:library -out:"$UNITY_CANVAS_HARNESS" -r:"$m/UnityEngine.dll" \
    -r:"$m/UnityEngine.UI.dll" -r:"$m/UnityEngine.CoreModule.dll" \
    -r:"$m/UnityEngine.UIModule.dll" crates/crysirror-unity/tests/fixtures/CanvasReparent.cs
cargo test --offline --locked --release -p crysirror-unity --features player --lib -- \
    render::static_world::volumes:: reparented_graphics input_frame::tests:: \
    animation::director::graph::tests:: --include-ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p crysirror-wgpu --test gpu_smoke --test mesh_programs -- \
    distance_glyph_reconstructs part_programs_test_depth depth_of_field_matches_sharp \
    camera_volume_glow gaussian_view_depth_fog_is_constant directional_lightmap_uses_atlas \
    --ignored --test-threads=1 --nocapture
cargo build --offline --locked --release -p crysirror-desktop --bin crysirror
```

## Observations

The six selected Metal tests passed, including the pre-existing curve
response. With a 64 × 64 synthetic point target and the title's 7 m focus,
129 mm focal length, f/19 and kernel 1, the horizontal footprint was 1,
1, 3, 5 and 7 pixels at 7, 8, 14, 25 and 1 m respectively. The last case
exercises the screen-size cap. The environment fingerprint is
`4b475e8bf656682e`.

All ten selected Unity tests passed. The reparenting harness uses the
installed Unity UI assembly and built-in shader resources, with no
Assembly-CSharp execution. The native hierarchy-only control left the
managed registry empty. The public SetParent path registered the descendant
once, including after a repeated same-parent call. RaycastAll and
ExecuteEvents dispatched a button click at (320, 240) that activated the
harness confirmation object exactly once. (12, 240) missed. Moving to a
second canvas transferred registration, and deactivation removed it.

The desktop release linked. These results cover the reproduced engine
defect. The actual game's dynamic row, UniRx subscription, dialog asset,
next scene, native save restoration and final visual appearance were not
played or verified. Test builds used the same per-package release codegen
overrides as the camera validation. Logs are under
`target/unity-validation/slot-focus-2018-20261213/`.
